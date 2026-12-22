pub const SERIES: [(&str,u64,usize);7] = [
    ("smoke",809369600,4),
    ("calibration",812646400,256),
    ("confirmation",815923200,256),
    ("a",819200000,1024),
    ("b",822476800,1024),
    ("train",825753600,4096),
    ("test",829030400,1024),
];

const fn duel(first: u64) -> [(&'static str,u64,usize);5] {
    let stride = 3276800;
    [
        ("smoke",first,4),
        ("calibration",first+stride,256),
        ("confirmation",first+2*stride,256),
        ("a",first+3*stride,1024),
        ("b",first+4*stride,1024),
    ]
}

pub const SAMPLED: [(&str,u64,usize);5] = duel(907673600);
pub const REFIT: [(&str,u64,usize);5] = duel(924057600);
pub const MASKED: [(&str,u64,usize);5] = duel(940441600);

pub const CHOICES: [(&str,u64,usize);5] = duel(999424000);

pub const ALLOCATION: [(&str,u64,usize);6] = [
    ("smoke",1045299200,4),
    ("calibration",1048576000,256),
    ("confirmation",1051852800,256),
    ("selection",1055129600,1024),
    ("a",1058406400,2048),
    ("b",1061683200,2048),
];

const fn learned(first: u64) -> [(&'static str,u64,usize);5] {
    let mut windows = duel(first);
    windows[3].2 = 4096;
    windows[4].2 = 4096;
    windows
}

pub const MARGINAL: [(&str,u64,usize);5] = learned(1068236800);
pub const DEPTH: [(&str,u64,usize);5] = learned(1084620800);

pub const TUNING: [(&str,u64,usize);2] = [
    ("smoke",1104281600,32),
    ("train",1107558400,4096),
];
pub const UPDATE: [(&str,u64,usize);5] = learned(1110835200);
