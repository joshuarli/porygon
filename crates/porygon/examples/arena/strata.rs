use pikapro::PokemonSet;

pub fn canonical(mut set: PokemonSet) -> PokemonSet {
    set.gender = None;
    set.moves.sort();
    set
}

pub fn group(sets: &mut [PokemonSet]) {
    let mut classes = Vec::new();
    sets.sort_by_cached_key(|set| {
        let key = canonical(set.clone());
        classes.iter().position(|s| *s == key).unwrap_or_else(|| {
            classes.push(key);
            classes.len() - 1
        })
    });
}

pub fn index(size: usize, offset: usize, draw: usize) -> usize {
    (offset + draw * size) % (3 * size) / 3
}

#[test]
fn uniform_marginals_and_contiguous_class_coverage() {
    for n in 1..=60 {
        for k in 0..3 {
            let mut counts = vec![0; n];
            for offset in 0..3*n { counts[index(n, offset, k)] += 1; }
            assert!(counts.iter().all(|&c| c == 3));
        }
        for width in 1..=n {
            let hits = (0..3*n).filter(|&offset| (0..3).any(|k| index(n, offset, k) < width)).count();
            assert_eq!(hits, 3 * n.min(3 * width));
        }
    }
}
