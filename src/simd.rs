use once_cell::sync::Lazy;
use rayon::prelude::*;
use std::env;

// Env-configurable parameters
static SIMD_MODE: Lazy<SimdMode> = Lazy::new(|| match env::var("SIMD_MODE").unwrap_or_else(|_| "auto".into()).to_lowercase().as_str() {
    "avx512" | "avx-512" | "avx_512" => SimdMode::Avx512,
    "avx2" => SimdMode::Avx2,
    "scalar" => SimdMode::Scalar,
    _ => SimdMode::Auto,
});

static CHUNK_SIZE: Lazy<usize> = Lazy::new(|| env::var("ANALYTICS_CHUNK_SIZE")
    .ok()
    .and_then(|v| v.parse::<usize>().ok())
    .filter(|&n| n > 0)
    .unwrap_or(32_768));

#[derive(Clone, Copy, Debug)]
enum SimdMode { Auto, Avx512, Avx2, Scalar }

// Public API used by handlers
pub fn parallel_sum_and_sumsq_f32(data: &[f32]) -> (f32, f32) {
    // Split data into configurable chunks and reduce in parallel
    let (sum, sumsq) = data
        .par_chunks(*CHUNK_SIZE)
        .map(|chunk| sum_and_sumsq_f32(chunk))
        .reduce(|| (0.0f32, 0.0f32), |a, b| (a.0 + b.0, a.1 + b.1));
    (sum, sumsq)
}

fn sum_and_sumsq_f32(data: &[f32]) -> (f32, f32) {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        match *SIMD_MODE {
            SimdMode::Avx512 => {
                if is_x86_feature_detected!("avx512f") {
                    unsafe { return avx512_sum_and_sumsq_f32(data) };
                }
            }
            SimdMode::Avx2 => {
                if is_x86_feature_detected!("avx2") {
                    unsafe { return avx2_sum_and_sumsq_f32(data) };
                }
            }
            SimdMode::Scalar => return scalar_sum_and_sumsq_f32(data),
            SimdMode::Auto => {
                if is_x86_feature_detected!("avx512f") {
                    unsafe { return avx512_sum_and_sumsq_f32(data) };
                }
                if is_x86_feature_detected!("avx2") {
                    unsafe { return avx2_sum_and_sumsq_f32(data) };
                }
            }
        }
        // If requested mode not supported, fall back to next best
        if is_x86_feature_detected!("avx2") {
            unsafe { return avx2_sum_and_sumsq_f32(data) };
        }
    }
    scalar_sum_and_sumsq_f32(data)
}

fn scalar_sum_and_sumsq_f32(data: &[f32]) -> (f32, f32) {
    let mut sum = 0.0f32;
    let mut sumsq = 0.0f32;
    // Unrolled loop
    let mut i = 0;
    let n = data.len();
    while i + 4 <= n {
        let a0 = data[i];
        let a1 = data[i + 1];
        let a2 = data[i + 2];
        let a3 = data[i + 3];
        sum += a0 + a1 + a2 + a3;
        sumsq += a0 * a0 + a1 * a1 + a2 * a2 + a3 * a3;
        i += 4;
    }
    while i < n {
        let v = data[i];
        sum += v;
        sumsq += v * v;
        i += 1;
    }
    (sum, sumsq)
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
use std::arch::x86_64::*;

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
unsafe fn avx2_sum_and_sumsq_f32(data: &[f32]) -> (f32, f32) {
    let mut sum = _mm256_setzero_ps();
    let mut sumsq = _mm256_setzero_ps();

    let chunks = data.chunks_exact(8);
    let remainder = chunks.remainder();
    for chunk in chunks {
        // Load 8 f32 values
        let v = _mm256_loadu_ps(chunk.as_ptr());
        sum = _mm256_add_ps(sum, v);
        let sq = _mm256_mul_ps(v, v);
        sumsq = _mm256_add_ps(sumsq, sq);
    }

    // Horizontal add of AVX registers
    let mut sum_arr = [0f32; 8];
    _mm256_storeu_ps(sum_arr.as_mut_ptr(), sum);
    let mut sumsq_arr = [0f32; 8];
    _mm256_storeu_ps(sumsq_arr.as_mut_ptr(), sumsq);

    let mut s = sum_arr.iter().copied().sum::<f32>();
    let mut ss = sumsq_arr.iter().copied().sum::<f32>();

    // Handle remainder using scalar
    for &v in remainder {
        s += v;
        ss += v * v;
    }
    (s, ss)
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
unsafe fn avx512_sum_and_sumsq_f32(data: &[f32]) -> (f32, f32) {
    // Requires avx512f at runtime (checked by caller)
    let mut sum = _mm512_setzero_ps();
    let mut sumsq = _mm512_setzero_ps();

    let chunks = data.chunks_exact(16);
    let remainder = chunks.remainder();
    for chunk in chunks {
        let v = _mm512_loadu_ps(chunk.as_ptr());
        sum = _mm512_add_ps(sum, v);
        let sq = _mm512_mul_ps(v, v);
        sumsq = _mm512_add_ps(sumsq, sq);
    }

    // Horizontal sum
    let mut sum_arr = [0f32; 16];
    _mm512_storeu_ps(sum_arr.as_mut_ptr(), sum);
    let mut sumsq_arr = [0f32; 16];
    _mm512_storeu_ps(sumsq_arr.as_mut_ptr(), sumsq);
    let mut s = sum_arr.iter().copied().sum::<f32>();
    let mut ss = sumsq_arr.iter().copied().sum::<f32>();

    for &v in remainder {
        s += v;
        ss += v * v;
    }
    (s, ss)
}
