/// Compute length-normalized Dynamic Time Warping (DTW) cosine distance between two
/// L2-normalized frame sequences using a generous Sakoe-Chiba warping band.
///
/// A generous warping band (40% of sequence length) explicitly accommodates variable
/// speaking speed and elongated syllables common in dysarthric speech.
pub fn dtw_cosine_distance(a: &[Vec<f32>], b: &[Vec<f32>]) -> f32 {
    let n = a.len();
    let m = b.len();
    if n == 0 || m == 0 {
        return 2.0;
    }

    // Reject extreme length ratios (> 3.2x) to prevent short noises matching long commands.
    let ratio = (n.max(m) as f32) / (n.min(m) as f32);
    if ratio > 3.2 {
        return 2.0;
    }

    let band = (((n.max(m) as f32) * 0.40).ceil() as usize).max(n.abs_diff(m) + 4);
    let inf = f32::INFINITY;

    let mut prev = vec![inf; m + 1];
    let mut curr = vec![inf; m + 1];
    prev[0] = 0.0;

    for i in 1..=n {
        curr.fill(inf);
        let center = (i * m) / n;
        let j_start = center.saturating_sub(band).max(1);
        let j_end = (center + band).min(m);

        for j in j_start..=j_end {
            let cost = cosine_distance(&a[i - 1], &b[j - 1]);
            let best_prev = prev[j].min(curr[j - 1]).min(prev[j - 1]);
            curr[j] = cost + best_prev;
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    let total = prev[m];
    if !total.is_finite() {
        return 2.0;
    }
    total / (n + m) as f32
}

#[inline]
fn cosine_distance(u: &[f32], v: &[f32]) -> f32 {
    let dot: f32 = u.iter().zip(v).map(|(x, y)| x * y).sum();
    (1.0 - dot.clamp(-1.0, 1.0)).max(0.0)
}
