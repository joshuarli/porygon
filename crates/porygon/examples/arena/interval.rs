pub(super) fn lower_at<const N: usize>(hist: &[usize; N], threshold: f64) -> f64 {
    let mut low = -1.;
    let mut high = 1.;
    for _ in 0..48 {
        let d = (low + high) / 2.;
        let mut sum = 0.;
        for k in 1..100 {
            let lambda = k as f64 / (100. * (1. + d));
            let log_product = hist.iter().enumerate().map(|(i, &n)| {
                let x = i as f64 * 2. / (N - 1) as f64 - 1.;
                n as f64 * (lambda * (x - d)).ln_1p()
            }).sum::<f64>();
            sum += log_product.exp();
        }
        if sum >= 99. * threshold { low = d; } else { high = d; }
    }
    low
}
