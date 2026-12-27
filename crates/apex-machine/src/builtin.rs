//! Programs that come with APEX, so that nobody needs a RISC-V compiler to try
//! it. They are built from guest/ by scripts/kernel.py and
//! scripts/guest_programs.py.

pub struct Builtin {
    pub name: &'static str,
    pub about: &'static str,
    pub elf: &'static [u8],
}

macro_rules! builtin {
    ($name:literal, $file:literal, $about:literal) => {
        Builtin {
            name: $name,
            about: $about,
            elf: include_bytes!(concat!("../../../guest/prebuilt/", $file, ".elf")),
        }
    };
}

pub const BUILTINS: &[Builtin] = &[
    builtin!("os", "apex-os", "APEX OS and its shell"),
    builtin!("hello", "hello", "prints a greeting"),
    builtin!("sum", "sum", "adds the numbers 1 to 100"),
    builtin!("sort", "sort", "sorts 5000 random numbers"),
    builtin!("matrix", "matrix", "multiplies two matrices"),
    builtin!("primes", "primes", "finds the primes below 100000"),
    builtin!("fibonacci", "fibonacci", "calls itself 57313 times"),
    builtin!("divide", "divide", "adds up digits by dividing"),
    builtin!("rows", "rows", "adds up a matrix along its rows"),
    builtin!("columns", "columns", "adds up a matrix down its columns"),
    builtin!("collide", "collide", "adds two arrays that share cache sets"),
];

pub fn builtin(name: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|b| b.name == name)
}
