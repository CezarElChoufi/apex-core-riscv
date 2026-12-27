//! What the browser is told must be what the machine did.

use apex_archlab::Config;
use apex_cpu::{decode, Cpu, Reg};
use apex_web::studio::{measure, programs, quote};
use apex_web::{explain, fields, Pause, Studio};

const FOREVER: u64 = u64::MAX;

#[test]
fn every_program_is_listed_and_loads() {
    let list = programs();
    for name in ["os", "sum", "sort", "matrix", "collide"] {
        assert!(list.contains(&format!("[\"{name}\",")), "{name} is missing");
        assert!(Studio::new(name).is_ok());
    }
    assert!(Studio::new("nothing").is_err());
}

#[test]
fn a_program_runs_to_its_end() {
    let mut s = Studio::new("sum").unwrap();
    assert_eq!(s.run(FOREVER, 10), Pause::Steps);
    assert!(s.state().contains("\"steps\":10,"));
    assert_eq!(s.run(FOREVER, 100_000), Pause::Finished);
    let state = s.state();
    assert!(state.contains("\"steps\":324,"), "as the apex command counts: {state}");
    assert!(state.contains("\"stopped\":\"guest exited successfully\""));
    s.reset();
    assert!(s.state().contains("\"steps\":0,") && s.state().contains("\"stopped\":null"));
}

#[test]
fn breakpoints_can_be_set_and_removed() {
    let mut s = Studio::new("sum").unwrap();
    let main = s.find("main").unwrap();
    s.toggle_breakpoint(main);
    assert_eq!(s.run(FOREVER, 100_000), Pause::Breakpoint);
    let state = s.state();
    assert!(state.contains(&format!("\"pc\":{main},")) && state.contains("\"place\":\"main\""));
    s.toggle_breakpoint(main);
    s.reset();
    assert_eq!(s.run(FOREVER, 100_000), Pause::Finished);
}

#[test]
fn the_console_works_in_both_directions() {
    let mut s = Studio::new("os").unwrap();
    s.type_keys(b"echo it works\r");
    assert_eq!(s.run(1_000_000, 50_000_000), Pause::Time);
    let text = String::from_utf8(s.console()).unwrap();
    assert!(text.contains("APEX OS") && text.contains("\r\nit works\r\napex> "), "{text}");
    assert!(s.console().is_empty(), "each byte is delivered once");
}

/// The scheduler view: two endless loops must appear by name and take turns.
#[test]
fn task_switches_are_reported() {
    let mut s = Studio::new("os").unwrap();
    s.type_keys(b"spin &\rspin &\r");
    s.run(1_000_000, 50_000_000);
    s.switches();
    s.run(2_000_000, 50_000_000);
    let list = s.switches();
    let events: Vec<&str> = list.split("],[").collect();
    // A tenth of a second in slices of 10 ms.
    assert!((8..=12).contains(&events.len()), "{list}");
    for pair in events.windows(2) {
        assert!(pair[0].contains("\"spin\""), "{list}");
        assert_ne!(pair[0].split(',').nth(1), pair[1].split(',').nth(1), "{list}");
    }
}

#[test]
fn memory_and_listing_refuse_what_is_not_ram() {
    let s = Studio::new("sum").unwrap();
    assert_eq!(s.memory(0x8000_0000, 4).len(), 4);
    assert!(s.memory(0x1000_0000, 4).is_empty(), "the console must not be read by looking");
    assert!(s.memory(0xffff_fffc, 8).is_empty());
    assert_eq!(s.listing(0x1000_0000, 4), "[]");
    assert!(s.listing(0x8000_0000, 1).starts_with("[[2147483648,"));
    assert_eq!(s.find("0x80000010"), Some(0x8000_0010));
    assert_eq!(s.find("nowhere!"), None);
}

/// The browser's lab and the published results come from the same code, and
/// must give the same numbers.
#[test]
fn the_lab_agrees_with_the_published_results() {
    let table = include_str!("../../../results/architecture.csv");
    let mut checked = 0;
    for row in table.lines().skip(1) {
        let cells: Vec<&str> = row.split(',').collect();
        if cells[0] != "breakdown" && cells[0] != "ways" {
            continue;
        }
        let mut request = format!("program={}\nfrom=main\n", cells[1]);
        if let Some(cache) = cells[3].strip_prefix("--dcache ") {
            request += &format!("dcache={cache}\n");
        }
        let answer = measure(&request).unwrap();
        let expected = format!("\"instructions\":{},\"cycles\":{},", cells[4], cells[5]);
        assert!(answer.contains(&expected), "{row}\n{answer}");
        checked += 1;
    }
    assert_eq!(checked, 9);
}

/// The diagram can start later in the program, without changing the result.
#[test]
fn the_timeline_can_skip_ahead() {
    let get =
        |skip: u32| measure(&format!("program=sum\nfrom=main\ntimeline=3\nskip={skip}")).unwrap();
    let (start, later) = (get(0), get(100));
    let split = |s: &str| {
        let (report, rows) = s.split_once(",\"timeline\":").unwrap();
        (report.to_string(), rows.to_string())
    };
    assert_eq!(split(&start).0, split(&later).0);
    assert!(split(&start).1.starts_with("[[2147485064,\"addi x5, x0, 100\",1,"), "{start}");
    assert_ne!(split(&start).1, split(&later).1);
}

#[test]
fn a_bad_request_is_explained() {
    for (request, word) in [
        ("program=none", "none"),
        ("dcache=5:32:1", "power of two"),
        ("colour=red", "colour"),
        ("nonsense", "nonsense"),
        ("from=nowhere", "nowhere"),
    ] {
        assert!(measure(request).unwrap_err().contains(word), "{request}");
    }
}

#[test]
fn every_setting_can_be_changed_by_name() {
    let mut c = Config::default();
    for (name, value) in [
        ("icache", "none"),
        ("dcache", "8k:64:4:fifo:through"),
        ("miss", "50"),
        ("predictor", "one-bit:64"),
        ("multiply", "5"),
        ("divide", "33"),
        ("forwarding", "no"),
    ] {
        let before = c;
        c.set(name, value).unwrap();
        assert_ne!(c, before, "{name}");
    }
    assert!(c.set("forwarding", "maybe").is_err() && c.set("dcache", "4k").is_err());
}

#[test]
fn instructions_are_explained_with_their_values() {
    let mut cpu = Cpu::new(0x8000_0000);
    for (n, v) in [(1, 5), (2, 7), (5, 0xffff_ffff)] {
        cpu.set_reg(Reg::new(n).unwrap(), v);
    }
    for (word, expected) in [
        (0x0020_81b3, "Puts x1 (5) plus x2 (7) in x3."),
        (0x0050_0093, "Puts the number 5 in x1."),
        (0x0000_8193, "Puts a copy of x1 (5) in x3."),
        (0x0000_0013, "Does nothing."),
        (0x0020_8463, "Is x1 (5) equal to x2 (7)? No: carries on with the next instruction."),
        (0x0020_9463, "Is x1 (5) different from x2 (7)? Yes: jumps to 0x80000008."),
        (0x0050_c463, "Is x1 (5) less than x5 (-1)? No: carries on with the next instruction."),
        (0x0050_e463, "Is x1 (5) less than (unsigned) x5 (4294967295)? Yes: jumps to 0x80000008."),
        (0x0020_a023, "Stores x2 (7) in memory at 0x5."),
        (0x0080_00ef, "Jumps to 0x80000008. Saves the return address in x1."),
        (0x0000_8067, "Jumps to the address in x1, 0x4."),
        (0x3420_2573, "Reads the control register mcause into x10."),
        (0x3050_9073, "Writes x1 (0x5) to the control register mtvec."),
    ] {
        assert_eq!(explain(decode(word).unwrap(), &cpu), expected, "{word:08x}");
    }
}

/// The coloured bit groups must cover all 32 bits exactly once.
#[test]
fn fields_cover_the_whole_word() {
    for opcode in [0x37, 0x17, 0x6f, 0x67, 0x63, 0x03, 0x23, 0x13, 0x33, 0x0f, 0x73, 0x00] {
        let mut next = 31;
        for f in fields(opcode) {
            assert_eq!(f.high as i32, next, "opcode {opcode:#x}, {}", f.name);
            next = f.low as i32 - 1;
        }
        assert_eq!(next, -1);
    }
}

#[test]
fn text_is_quoted_for_json() {
    assert_eq!(quote("a\"b\\c\n"), r#""a\"b\\c\u000a""#);
}
