//! Classic machine learning, like scikit-learn: linear and logistic regression,
//! nearest neighbours, k-means, PCA, naive Bayes, decision trees, random forests,
//! scalers, train/test splitting and metrics.
//!
//! Conventions: `x` is `[n_samples, n_features]`; `y` is `[n_samples]` (class
//! numbers 0, 1, 2, ... stored as floats for classifiers, plain values for
//! regressors). Sums that can lose precision (normal equations, covariance,
//! eigenvalues) are done in `f64` and stored back as `f32` tensors.
//!
//! All models can be held as one [`Model`] value, so a caller can keep them in a
//! single table and use the same `predict`, `transform` and `score` calls.

use crate::tensor::fmt_shape;
use crate::{Result, Tensor, bail, rng};

// ============================================================ shared helpers

/// Checks that `x` is a non-empty matrix and returns `(rows, columns)`.
fn dims2(x: &Tensor, what: &str) -> Result<(usize, usize)> {
    if x.ndim() != 2 {
        bail!("{what} must be 2-D [rows, columns], got shape {}", fmt_shape(x.shape()));
    }
    let (n, d) = (x.shape()[0], x.shape()[1]);
    if n == 0 || d == 0 {
        bail!("{what} is empty (shape {})", fmt_shape(x.shape()));
    }
    Ok((n, d))
}

fn rows_of(y: &Tensor) -> usize {
    if y.ndim() == 0 { 1 } else { y.shape()[0] }
}

/// Checks `x` against `y` (same number of rows) and returns `(rows, columns)` of `x`.
fn check_xy(x: &Tensor, y: &Tensor) -> Result<(usize, usize)> {
    let (n, d) = dims2(x, "X")?;
    let m = rows_of(y);
    if m != n {
        bail!("X has {n} rows but y has {m} values");
    }
    Ok((n, d))
}

/// Like [`check_xy`] but `y` must be a plain list of values.
fn check_xy_vec(x: &Tensor, y: &Tensor) -> Result<(usize, usize)> {
    let r = check_xy(x, y)?;
    if y.ndim() != 1 {
        bail!("y must be a 1-D list of {} values, got shape {}", r.0, fmt_shape(y.shape()));
    }
    Ok(r)
}

/// Checks that `x` has the `d` columns a model was fitted with; returns the row count.
fn check_cols(x: &Tensor, d: usize) -> Result<usize> {
    let (n, c) = dims2(x, "X")?;
    if c != d {
        bail!("X has {c} columns but the model was fitted with {d}");
    }
    Ok(n)
}

fn to_f64(t: &Tensor) -> Vec<f64> {
    t.data().iter().map(|&v| f64::from(v)).collect()
}

fn to_f32_tensor(shape: &[usize], v: &[f64]) -> Result<Tensor> {
    Tensor::new(shape, v.iter().map(|&x| x as f32).collect())
}

/// Class numbers of `y` and the class count (largest number + 1).
fn to_classes(y: &Tensor) -> Result<(Vec<usize>, usize)> {
    let mut out = Vec::with_capacity(y.numel());
    let mut top = 0usize;
    for &v in y.data() {
        let r = v.round();
        if !v.is_finite() || r < 0.0 || (v - r).abs() > 1e-4 {
            bail!("class labels must be whole numbers 0, 1, 2, ... but found {v}");
        }
        let c = r as usize;
        top = top.max(c);
        out.push(c);
    }
    if out.is_empty() {
        bail!("y is empty");
    }
    Ok((out, top + 1))
}

fn argmax_rows(t: &Tensor) -> Result<Tensor> {
    t.arg_axis(1, false, true)
}

fn mean_std(x: &Tensor) -> (Vec<f64>, Vec<f64>) {
    let (n, d) = (x.shape()[0], x.shape()[1]);
    let xs = x.data();
    let mut mean = vec![0.0f64; d];
    for r in 0..n {
        for j in 0..d {
            mean[j] += f64::from(xs[r * d + j]);
        }
    }
    for m in &mut mean {
        *m /= n as f64;
    }
    let mut var = vec![0.0f64; d];
    for r in 0..n {
        for j in 0..d {
            let t = f64::from(xs[r * d + j]) - mean[j];
            var[j] += t * t;
        }
    }
    let std = var.iter().map(|v| (v / n as f64).sqrt()).collect();
    (mean, std)
}

// ================================================================ linear algebra

/// Solves `A X = B` for a symmetric positive definite `A` (n x n) by Cholesky
/// factorization; `B` is n x t. Returns `None` when `A` is not positive definite.
fn cholesky_solve(a: &[f64], n: usize, b: &[f64], t: usize) -> Option<Vec<f64>> {
    let mut l = vec![0.0f64; n * n];
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= l[i * n + k] * l[j * n + k];
            }
            if i == j {
                if !s.is_finite() || s <= 1e-10 * a[i * n + i].abs() || s <= 0.0 {
                    return None;
                }
                l[i * n + i] = s.sqrt();
            } else {
                l[i * n + j] = s / l[j * n + j];
            }
        }
    }
    let mut x = b.to_vec();
    for c in 0..t {
        for i in 0..n {
            let mut s = x[i * t + c];
            for k in 0..i {
                s -= l[i * n + k] * x[k * t + c];
            }
            x[i * t + c] = s / l[i * n + i];
        }
        for i in (0..n).rev() {
            let mut s = x[i * t + c];
            for k in i + 1..n {
                s -= l[k * n + i] * x[k * t + c];
            }
            x[i * t + c] = s / l[i * n + i];
        }
    }
    Some(x)
}

/// Like [`cholesky_solve`], but when `A` is singular a tiny ridge is added to the
/// diagonal (growing tenfold per retry) so a least-squares answer always comes back.
fn solve_spd(a: &[f64], n: usize, b: &[f64], t: usize) -> Vec<f64> {
    if let Some(x) = cholesky_solve(a, n, b, t) {
        return x;
    }
    let trace: f64 = (0..n).map(|i| a[i * n + i]).sum();
    let mut eps = (trace / n as f64).max(1e-12) * 1e-10;
    let mut m = a.to_vec();
    for _ in 0..16 {
        for i in 0..n {
            m[i * n + i] = a[i * n + i] + eps;
        }
        if let Some(x) = cholesky_solve(&m, n, b, t) {
            return x;
        }
        eps *= 10.0;
    }
    vec![0.0; n * t]
}

/// Eigen decomposition of a symmetric `n` x `n` matrix (row-major) by cyclic
/// Jacobi rotations. Returns the eigenvalues in descending order and, row by row,
/// the matching unit eigenvectors (`vectors[i * n + k]` is entry `k` of vector `i`).
pub fn symmetric_eigen(a: &[f64], n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut m = a.to_vec();
    let mut v = vec![0.0f64; n * n];
    for i in 0..n {
        v[i * n + i] = 1.0;
    }
    let total: f64 = m.iter().map(|x| x * x).sum();
    for _sweep in 0..100 {
        let mut off = 0.0;
        for p in 0..n {
            for q in p + 1..n {
                off += m[p * n + q] * m[p * n + q];
            }
        }
        if off <= 1e-30 * total || off == 0.0 {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                let apq = m[p * n + q];
                if apq.abs() < 1e-300 {
                    continue;
                }
                let theta = (m[q * n + q] - m[p * n + p]) / (2.0 * apq);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..n {
                    let (akp, akq) = (m[k * n + p], m[k * n + q]);
                    m[k * n + p] = c * akp - s * akq;
                    m[k * n + q] = s * akp + c * akq;
                }
                for k in 0..n {
                    let (apk, aqk) = (m[p * n + k], m[q * n + k]);
                    m[p * n + k] = c * apk - s * aqk;
                    m[q * n + k] = s * apk + c * aqk;
                }
                for k in 0..n {
                    let (vkp, vkq) = (v[k * n + p], v[k * n + q]);
                    v[k * n + p] = c * vkp - s * vkq;
                    v[k * n + q] = s * vkp + c * vkq;
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| m[j * n + j].total_cmp(&m[i * n + i]));
    let values = order.iter().map(|&i| m[i * n + i]).collect();
    let mut vectors = vec![0.0f64; n * n];
    for (row, &col) in order.iter().enumerate() {
        for k in 0..n {
            vectors[row * n + k] = v[k * n + col];
        }
    }
    (values, vectors)
}

// ================================================================= linear models

/// Least squares of centered data: returns `(coef [d, t], intercept [t])`.
fn fit_linear(x: &Tensor, y: &Tensor, alpha: f64) -> Result<(Tensor, Tensor, bool)> {
    let (n, d) = check_xy(x, y)?;
    let (t, multi) = match y.ndim() {
        1 => (1, false),
        2 => (y.shape()[1], true),
        _ => bail!("y must be [n] or [n, outputs], got shape {}", fmt_shape(y.shape())),
    };
    if t == 0 {
        bail!("y has no output columns");
    }
    let (xs, ys) = (x.data(), y.data());
    let mut xm = vec![0.0f64; d];
    let mut ym = vec![0.0f64; t];
    for r in 0..n {
        for j in 0..d {
            xm[j] += f64::from(xs[r * d + j]);
        }
        for c in 0..t {
            ym[c] += f64::from(ys[r * t + c]);
        }
    }
    xm.iter_mut().chain(ym.iter_mut()).for_each(|v| *v /= n as f64);
    let mut a = vec![0.0f64; d * d];
    let mut b = vec![0.0f64; d * t];
    let mut row = vec![0.0f64; d];
    for r in 0..n {
        for j in 0..d {
            row[j] = f64::from(xs[r * d + j]) - xm[j];
        }
        for j in 0..d {
            let rj = row[j];
            for k in j..d {
                a[j * d + k] += rj * row[k];
            }
            for c in 0..t {
                b[j * t + c] += rj * (f64::from(ys[r * t + c]) - ym[c]);
            }
        }
    }
    for j in 0..d {
        for k in 0..j {
            a[j * d + k] = a[k * d + j];
        }
        a[j * d + j] += alpha;
    }
    let w = solve_spd(&a, d, &b, t);
    let intercept: Vec<f64> = (0..t).map(|c| ym[c] - (0..d).map(|j| xm[j] * w[j * t + c]).sum::<f64>()).collect();
    Ok((to_f32_tensor(&[d, t], &w)?, to_f32_tensor(&[t], &intercept)?, multi))
}

fn linear_predict(coef: &Tensor, intercept: &Tensor, multi: bool, x: &Tensor) -> Result<Tensor> {
    check_cols(x, coef.shape()[0])?;
    let out = x.matmul(coef)?.add(intercept)?;
    if multi { Ok(out) } else { out.reshape(&[-1]) }
}

fn linear_params(coef: &Tensor, intercept: &Tensor, multi: bool) -> Vec<(String, Tensor)> {
    let (c, i) = if multi {
        (coef.clone(), intercept.clone())
    } else {
        (coef.reshape(&[-1]).unwrap_or_else(|_| coef.clone()), Tensor::scalar(intercept.data()[0]))
    };
    vec![("coef".into(), c), ("intercept".into(), i)]
}

/// Ordinary least squares with an intercept.
#[derive(Clone, Debug)]
pub struct LinearRegression {
    coef: Tensor,
    intercept: Tensor,
    multi: bool,
}

impl LinearRegression {
    /// Fits `y ~ x`. `y` is `[n]`, or `[n, outputs]` for several targets at once.
    /// Uses the normal equations solved by Cholesky; a singular problem (for example
    /// duplicate columns) gets a tiny ridge so it still returns a sensible fit.
    pub fn fit(x: &Tensor, y: &Tensor) -> Result<LinearRegression> {
        let (coef, intercept, multi) = fit_linear(x, y, 0.0)?;
        Ok(LinearRegression { coef, intercept, multi })
    }

    pub fn predict(&self, x: &Tensor) -> Result<Tensor> {
        linear_predict(&self.coef, &self.intercept, self.multi, x)
    }
}

/// Least squares with an L2 penalty on the coefficients (the intercept is free).
#[derive(Clone, Debug)]
pub struct Ridge {
    coef: Tensor,
    intercept: Tensor,
    multi: bool,
    pub alpha: f32,
}

impl Ridge {
    /// Minimizes `|y - Xw - b|^2 + alpha |w|^2`. `alpha` must be 0 or more.
    pub fn fit(x: &Tensor, y: &Tensor, alpha: f32) -> Result<Ridge> {
        if alpha < 0.0 || !alpha.is_finite() {
            bail!("Ridge alpha must be 0 or more, got {alpha}");
        }
        let (coef, intercept, multi) = fit_linear(x, y, f64::from(alpha))?;
        Ok(Ridge { coef, intercept, multi, alpha })
    }

    pub fn predict(&self, x: &Tensor) -> Result<Tensor> {
        linear_predict(&self.coef, &self.intercept, self.multi, x)
    }
}

/// Multinomial (softmax) logistic regression; two classes work as the binary case.
#[derive(Clone, Debug)]
pub struct LogisticRegression {
    /// `[features, classes]`, for the original (unscaled) features.
    coef: Tensor,
    /// `[classes]`
    intercept: Tensor,
}

impl LogisticRegression {
    /// Full-batch gradient descent on the cross-entropy loss with an L2 penalty
    /// `l2` on the weights. The features are standardized internally while
    /// training, so a learning rate around 0.1 and a few hundred epochs work for
    /// data of any scale; the stored weights apply to the original features.
    pub fn fit(x: &Tensor, y: &Tensor, lr: f32, epochs: usize, l2: f32) -> Result<LogisticRegression> {
        let (n, d) = check_xy_vec(x, y)?;
        if lr <= 0.0 || !lr.is_finite() {
            bail!("learning rate must be above 0, got {lr}");
        }
        if epochs == 0 {
            bail!("epochs must be at least 1");
        }
        if l2 < 0.0 || l2.is_nan() {
            bail!("l2 must be 0 or more, got {l2}");
        }
        let (labels, k) = to_classes(y)?;
        if k < 2 {
            bail!("logistic regression needs at least 2 classes, y only has class 0");
        }
        let (mean, std) = mean_std(x);
        let std: Vec<f64> = std.iter().map(|&s| if s > 1e-12 { s } else { 1.0 }).collect();
        let mut xs = Vec::with_capacity(n * d);
        for r in 0..n {
            for j in 0..d {
                xs.push(((f64::from(x.data()[r * d + j]) - mean[j]) / std[j]) as f32);
            }
        }
        let xs = Tensor::new(&[n, d], xs)?;
        let xt = xs.t()?;
        let target = Tensor::from_vec(labels.iter().map(|&c| c as f32).collect()).one_hot(k)?;
        let mut w = Tensor::zeros(&[d, k]);
        let mut b = Tensor::zeros(&[k]);
        let inv_n = 1.0 / n as f32;
        for _ in 0..epochs {
            let p = xs.matmul(&w)?.add(&b)?.softmax(1)?;
            let g = p.sub(&target)?;
            let mut gw = xt.matmul(&g)?.mul_scalar(inv_n);
            gw.add_scaled_(&w, l2)?;
            let gb = g.sum_axis(0, false)?.mul_scalar(inv_n);
            w.add_scaled_(&gw, -lr)?;
            b.add_scaled_(&gb, -lr)?;
        }
        // map back to the original feature scale
        let mut coef = vec![0.0f32; d * k];
        let mut intercept = vec![0.0f64; k];
        for c in 0..k {
            intercept[c] = f64::from(b.data()[c]);
            for j in 0..d {
                let wj = f64::from(w.data()[j * k + c]) / std[j];
                coef[j * k + c] = wj as f32;
                intercept[c] -= mean[j] * wj;
            }
        }
        Ok(LogisticRegression { coef: Tensor::new(&[d, k], coef)?, intercept: to_f32_tensor(&[k], &intercept)? })
    }

    pub fn n_classes(&self) -> usize {
        self.coef.shape()[1]
    }

    /// `[n, classes]` probabilities.
    pub fn predict_proba(&self, x: &Tensor) -> Result<Tensor> {
        check_cols(x, self.coef.shape()[0])?;
        x.matmul(&self.coef)?.add(&self.intercept)?.softmax(1)
    }

    pub fn predict(&self, x: &Tensor) -> Result<Tensor> {
        argmax_rows(&self.predict_proba(x)?)
    }
}

// ============================================================= nearest neighbours

/// k nearest neighbours, as a classifier (majority vote) or a regressor (mean).
#[derive(Clone, Debug)]
pub struct Knn {
    train: Tensor,
    /// `[features, samples]`
    train_t: Tensor,
    norms: Vec<f32>,
    y: Vec<f32>,
    labels: Vec<usize>,
    k: usize,
    classify: bool,
    n_classes: usize,
}

impl Knn {
    /// Stores the training data. Prediction uses the Euclidean distance.
    pub fn fit(x: &Tensor, y: &Tensor, k: usize, classify: bool) -> Result<Knn> {
        let (n, d) = check_xy_vec(x, y)?;
        if k == 0 {
            bail!("k must be at least 1");
        }
        if k > n {
            bail!("k is {k} but there are only {n} training rows");
        }
        let (labels, n_classes) = if classify { to_classes(y)? } else { (Vec::new(), 0) };
        let norms = (0..n).map(|r| x.data()[r * d..(r + 1) * d].iter().map(|v| v * v).sum()).collect();
        Ok(Knn {
            train: x.clone(),
            train_t: x.t()?,
            norms,
            y: y.data().to_vec(),
            labels,
            k,
            classify,
            n_classes,
        })
    }

    /// For each query row, the `k` nearest training rows as (squared distance, row).
    fn neighbors(&self, x: &Tensor) -> Result<Vec<Vec<(f32, usize)>>> {
        let d = self.train.shape()[1];
        let n_train = self.train.shape()[0];
        let nq = check_cols(x, d)?;
        let mut out = Vec::with_capacity(nq);
        const BLOCK: usize = 1024;
        for start in (0..nq).step_by(BLOCK) {
            let end = (start + BLOCK).min(nq);
            let chunk = Tensor::new(&[end - start, d], x.data()[start * d..end * d].to_vec())?;
            let cross = chunk.matmul(&self.train_t)?;
            for r in 0..end - start {
                let q = &chunk.data()[r * d..(r + 1) * d];
                let qn: f32 = q.iter().map(|v| v * v).sum();
                let mut cand: Vec<(f32, usize)> = (0..n_train)
                    .map(|i| ((qn + self.norms[i] - 2.0 * cross.data()[r * n_train + i]).max(0.0), i))
                    .collect();
                if self.k < n_train {
                    cand.select_nth_unstable_by(self.k - 1, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                    cand.truncate(self.k);
                }
                cand.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                out.push(cand);
            }
        }
        Ok(out)
    }

    /// Class numbers (classifier) or neighbour means (regressor). Ties between
    /// classes go to the one whose neighbours are closer in total.
    pub fn predict(&self, x: &Tensor) -> Result<Tensor> {
        let near = self.neighbors(x)?;
        if !self.classify {
            return Ok(Tensor::from_vec(
                near.iter().map(|nb| (nb.iter().map(|&(_, i)| f64::from(self.y[i])).sum::<f64>() / nb.len() as f64) as f32).collect(),
            ));
        }
        let mut out = Vec::with_capacity(near.len());
        for nb in &near {
            let mut votes = vec![0usize; self.n_classes];
            let mut dist = vec![0.0f64; self.n_classes];
            for &(d2, i) in nb {
                votes[self.labels[i]] += 1;
                dist[self.labels[i]] += f64::from(d2).sqrt();
            }
            let mut best = 0;
            for c in 1..self.n_classes {
                if votes[c] > votes[best] || (votes[c] == votes[best] && votes[c] > 0 && dist[c] < dist[best]) {
                    best = c;
                }
            }
            out.push(best as f32);
        }
        Ok(Tensor::from_vec(out))
    }

    /// `[n, classes]` fractions of the neighbours voting for each class.
    pub fn predict_proba(&self, x: &Tensor) -> Result<Tensor> {
        if !self.classify {
            bail!("predict_proba needs a classifier; this k-nearest-neighbours model is a regressor");
        }
        let near = self.neighbors(x)?;
        let mut out = vec![0.0f32; near.len() * self.n_classes];
        for (r, nb) in near.iter().enumerate() {
            for &(_, i) in nb {
                out[r * self.n_classes + self.labels[i]] += 1.0 / nb.len() as f32;
            }
        }
        Tensor::new(&[near.len(), self.n_classes], out)
    }
}

// ==================================================================== k-means

/// k-means clustering (k-means++ start, Lloyd iterations).
#[derive(Clone, Debug)]
pub struct KMeans {
    centroids: Tensor,
    pub inertia: f32,
    pub n_iter: usize,
}

fn sq_dist(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum()
}

impl KMeans {
    /// Runs k-means `n_init` times from different k-means++ starts and keeps the
    /// run with the lowest inertia (sum of squared distances to the centroids).
    pub fn fit(x: &Tensor, k: usize, max_iter: usize, n_init: usize) -> Result<KMeans> {
        let (n, d) = dims2(x, "X")?;
        if k == 0 || k > n {
            bail!("k must be between 1 and the number of rows ({n}), got {k}");
        }
        let data = to_f64(x);
        let max_iter = max_iter.max(1);
        let mut best: Option<(Vec<f64>, f64, usize)> = None;
        for _ in 0..n_init.max(1) {
            let run = kmeans_once(&data, n, d, k, max_iter);
            if best.as_ref().is_none_or(|b| run.1 < b.1) {
                best = Some(run);
            }
        }
        let (c, inertia, n_iter) = best.unwrap_or_default();
        Ok(KMeans { centroids: to_f32_tensor(&[k, d], &c)?, inertia: inertia as f32, n_iter })
    }

    pub fn n_clusters(&self) -> usize {
        self.centroids.shape()[0]
    }

    /// Distance from each row to each centroid, `[n, k]`.
    pub fn transform(&self, x: &Tensor) -> Result<Tensor> {
        let (k, d) = (self.centroids.shape()[0], self.centroids.shape()[1]);
        let n = check_cols(x, d)?;
        let c = self.centroids.data();
        let mut out = Vec::with_capacity(n * k);
        for r in 0..n {
            let row = &x.data()[r * d..(r + 1) * d];
            for j in 0..k {
                let s: f64 = row.iter().zip(&c[j * d..(j + 1) * d]).map(|(&a, &b)| f64::from(a - b).powi(2)).sum();
                out.push(s.sqrt() as f32);
            }
        }
        Tensor::new(&[n, k], out)
    }

    /// Cluster number of the nearest centroid for each row.
    pub fn predict(&self, x: &Tensor) -> Result<Tensor> {
        self.transform(x)?.arg_axis(1, false, false)
    }

    /// The negative inertia of `x` (higher is better), like scikit-learn.
    pub fn score(&self, x: &Tensor) -> Result<f32> {
        let d = self.transform(x)?.arg_axis(1, false, false)?;
        let dist = self.transform(x)?;
        let k = self.n_clusters();
        let total: f64 = d.data().iter().enumerate().map(|(r, &c)| f64::from(dist.data()[r * k + c as usize]).powi(2)).sum();
        Ok(-(total as f32))
    }
}

/// One k-means run. Returns (centroids, inertia, iterations).
fn kmeans_once(data: &[f64], n: usize, d: usize, k: usize, max_iter: usize) -> (Vec<f64>, f64, usize) {
    let row = |i: usize| &data[i * d..(i + 1) * d];
    // k-means++: each new centre is drawn with probability proportional to the
    // squared distance to the nearest centre chosen so far
    let mut cent = vec![0.0f64; k * d];
    let first = rng::with(|r| r.below(n));
    cent[..d].copy_from_slice(row(first));
    let mut near: Vec<f64> = (0..n).map(|i| sq_dist(row(i), &cent[..d])).collect();
    for c in 1..k {
        let total: f64 = near.iter().sum();
        let pick = if total <= 0.0 {
            rng::with(|r| r.below(n))
        } else {
            let target = rng::with(|r| r.uniform_f64()) * total;
            let mut acc = 0.0;
            let mut chosen = n - 1;
            for (i, &w) in near.iter().enumerate() {
                acc += w;
                if acc > target && w > 0.0 {
                    chosen = i;
                    break;
                }
            }
            chosen
        };
        cent[c * d..(c + 1) * d].copy_from_slice(row(pick));
        for (i, slot) in near.iter_mut().enumerate() {
            *slot = slot.min(sq_dist(row(i), &cent[c * d..(c + 1) * d]));
        }
    }
    let mut labels = vec![usize::MAX; n];
    let mut iters = 0;
    let mut assign_dist = vec![0.0f64; n];
    for it in 0..max_iter {
        iters = it + 1;
        let mut changed = false;
        for i in 0..n {
            let mut bj = 0;
            let mut bd = f64::INFINITY;
            for j in 0..k {
                let dd = sq_dist(row(i), &cent[j * d..(j + 1) * d]);
                if dd < bd {
                    bd = dd;
                    bj = j;
                }
            }
            assign_dist[i] = bd;
            if labels[i] != bj {
                labels[i] = bj;
                changed = true;
            }
        }
        let mut sums = vec![0.0f64; k * d];
        let mut counts = vec![0usize; k];
        for i in 0..n {
            counts[labels[i]] += 1;
            for j in 0..d {
                sums[labels[i] * d + j] += data[i * d + j];
            }
        }
        for c in 0..k {
            if counts[c] == 0 {
                // an empty cluster takes the point that is worst served right now
                let far = (0..n).max_by(|&a, &b| assign_dist[a].total_cmp(&assign_dist[b])).unwrap_or(0);
                cent[c * d..(c + 1) * d].copy_from_slice(row(far));
                assign_dist[far] = 0.0;
                changed = true;
            } else {
                for j in 0..d {
                    cent[c * d + j] = sums[c * d + j] / counts[c] as f64;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let inertia = (0..n).map(|i| (0..k).map(|j| sq_dist(row(i), &cent[j * d..(j + 1) * d])).fold(f64::INFINITY, f64::min)).sum();
    (cent, inertia, iters)
}

// ======================================================================== PCA

/// Principal component analysis.
#[derive(Clone, Debug)]
pub struct Pca {
    mean: Tensor,
    /// `[components, features]`, one unit vector per row.
    components: Tensor,
    explained_variance: Tensor,
    explained_variance_ratio: Tensor,
}

impl Pca {
    /// Centers the data, builds the covariance matrix in `f64` and takes its
    /// eigenvectors by Jacobi rotations. Components are ordered by variance and
    /// each is flipped so its entry with the largest magnitude is positive.
    pub fn fit(x: &Tensor, n_components: usize) -> Result<Pca> {
        let (n, d) = dims2(x, "X")?;
        if n_components == 0 || n_components > d {
            bail!("n_components must be between 1 and the number of columns ({d}), got {n_components}");
        }
        let (mean, _) = mean_std(x);
        let xs = x.data();
        let mut cov = vec![0.0f64; d * d];
        let mut row = vec![0.0f64; d];
        for r in 0..n {
            for j in 0..d {
                row[j] = f64::from(xs[r * d + j]) - mean[j];
            }
            for j in 0..d {
                for k in j..d {
                    cov[j * d + k] += row[j] * row[k];
                }
            }
        }
        let denom = (n.max(2) - 1) as f64;
        for j in 0..d {
            for k in j..d {
                cov[j * d + k] /= denom;
                cov[k * d + j] = cov[j * d + k];
            }
        }
        let (values, vectors) = symmetric_eigen(&cov, d);
        let values: Vec<f64> = values.iter().map(|&v| v.max(0.0)).collect();
        let total: f64 = values.iter().sum();
        let mut comps = Vec::with_capacity(n_components * d);
        for c in 0..n_components {
            let v = &vectors[c * d..(c + 1) * d];
            let mut big = 0;
            for (j, &e) in v.iter().enumerate() {
                if e.abs() > v[big].abs() + 1e-12 {
                    big = j;
                }
            }
            let sign = if v[big] < 0.0 { -1.0 } else { 1.0 };
            comps.extend(v.iter().map(|&e| e * sign));
        }
        let ratio: Vec<f64> = values[..n_components].iter().map(|&v| if total > 0.0 { v / total } else { 0.0 }).collect();
        Ok(Pca {
            mean: to_f32_tensor(&[d], &mean)?,
            components: to_f32_tensor(&[n_components, d], &comps)?,
            explained_variance: to_f32_tensor(&[n_components], &values[..n_components])?,
            explained_variance_ratio: to_f32_tensor(&[n_components], &ratio)?,
        })
    }

    /// Projects rows onto the components: `[n, n_components]`.
    pub fn transform(&self, x: &Tensor) -> Result<Tensor> {
        check_cols(x, self.mean.numel())?;
        x.sub(&self.mean)?.matmul(&self.components.t()?)
    }

    /// Maps component scores back to the original feature space.
    pub fn inverse_transform(&self, z: &Tensor) -> Result<Tensor> {
        let (_, c) = dims2(z, "Z")?;
        if c != self.components.shape()[0] {
            bail!("Z has {c} columns but the model has {} components", self.components.shape()[0]);
        }
        z.matmul(&self.components)?.add(&self.mean)
    }
}

// ============================================================== Gaussian Bayes

/// Gaussian naive Bayes classifier.
#[derive(Clone, Debug)]
pub struct GaussianNb {
    prior: Tensor,
    /// `[classes, features]` means
    theta: Tensor,
    /// `[classes, features]` variances (with the smoothing added)
    var: Tensor,
    counts: Vec<usize>,
}

impl GaussianNb {
    /// Per class and feature mean and variance; `1e-9` times the largest feature
    /// variance is added to every variance, like scikit-learn's `var_smoothing`.
    pub fn fit(x: &Tensor, y: &Tensor) -> Result<GaussianNb> {
        let (n, d) = check_xy_vec(x, y)?;
        let (labels, k) = to_classes(y)?;
        let xs = x.data();
        let mut counts = vec![0usize; k];
        let mut theta = vec![0.0f64; k * d];
        for r in 0..n {
            counts[labels[r]] += 1;
            for j in 0..d {
                theta[labels[r] * d + j] += f64::from(xs[r * d + j]);
            }
        }
        for c in 0..k {
            for j in 0..d {
                if counts[c] > 0 {
                    theta[c * d + j] /= counts[c] as f64;
                }
            }
        }
        let mut var = vec![0.0f64; k * d];
        for r in 0..n {
            for j in 0..d {
                let t = f64::from(xs[r * d + j]) - theta[labels[r] * d + j];
                var[labels[r] * d + j] += t * t;
            }
        }
        let (_, all_std) = mean_std(x);
        let eps = 1e-9 * all_std.iter().map(|s| s * s).fold(0.0, f64::max);
        for c in 0..k {
            for j in 0..d {
                var[c * d + j] = if counts[c] > 0 { var[c * d + j] / counts[c] as f64 + eps } else { 1.0 };
                if var[c * d + j] <= 0.0 {
                    var[c * d + j] = 1e-12;
                }
            }
        }
        let prior: Vec<f64> = counts.iter().map(|&c| c as f64 / n as f64).collect();
        Ok(GaussianNb {
            prior: to_f32_tensor(&[k], &prior)?,
            theta: to_f32_tensor(&[k, d], &theta)?,
            var: to_f32_tensor(&[k, d], &var)?,
            counts,
        })
    }

    pub fn n_classes(&self) -> usize {
        self.counts.len()
    }

    /// `[n, classes]` probabilities (0 for a class number that never occurred).
    pub fn predict_proba(&self, x: &Tensor) -> Result<Tensor> {
        let (k, d) = (self.theta.shape()[0], self.theta.shape()[1]);
        let n = check_cols(x, d)?;
        let (theta, var, prior) = (self.theta.data(), self.var.data(), self.prior.data());
        let mut out = Vec::with_capacity(n * k);
        let mut joint = vec![f64::NEG_INFINITY; k];
        for r in 0..n {
            let row = &x.data()[r * d..(r + 1) * d];
            for c in 0..k {
                if self.counts[c] == 0 {
                    joint[c] = f64::NEG_INFINITY;
                    continue;
                }
                let mut s = f64::from(prior[c]).ln();
                for j in 0..d {
                    let v = f64::from(var[c * d + j]);
                    let t = f64::from(row[j]) - f64::from(theta[c * d + j]);
                    s -= 0.5 * ((std::f64::consts::TAU * v).ln() + t * t / v);
                }
                joint[c] = s;
            }
            let m = joint.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let e: Vec<f64> = joint.iter().map(|&j| (j - m).exp()).collect();
            let z: f64 = e.iter().sum();
            out.extend(e.iter().map(|&v| (v / z) as f32));
        }
        Tensor::new(&[n, k], out)
    }

    pub fn predict(&self, x: &Tensor) -> Result<Tensor> {
        argmax_rows(&self.predict_proba(x)?)
    }
}

// ===================================================================== trees

const NO_CHILD: usize = usize::MAX;

#[derive(Clone, Debug)]
struct Node {
    feature: usize,
    threshold: f32,
    left: usize,
    right: usize,
    /// class fractions (classifier) or `[mean]` (regressor)
    value: Vec<f32>,
}

#[derive(Clone, Debug)]
struct Tree {
    nodes: Vec<Node>,
    /// normalized to sum to 1 (all 0 when the tree never split)
    importances: Vec<f32>,
}

impl Tree {
    fn leaf(&self, row: &[f32]) -> &[f32] {
        let mut i = 0;
        loop {
            let n = &self.nodes[i];
            if n.left == NO_CHILD {
                return &n.value;
            }
            i = if row[n.feature] <= n.threshold { n.left } else { n.right };
        }
    }
}

/// The data and limits a tree is grown from.
struct Grower<'a> {
    x: &'a [f32],
    d: usize,
    y: &'a [f32],
    labels: &'a [usize],
    k: usize,
    classify: bool,
    max_depth: usize,
    min_split: usize,
    /// 0 = look at every feature at each split
    max_features: usize,
    imp: Vec<f64>,
    nodes: Vec<Node>,
}

impl Grower<'_> {
    fn leaf_value(&self, idx: &[usize]) -> Vec<f32> {
        let m = idx.len() as f64;
        if self.classify {
            let mut v = vec![0.0f64; self.k];
            for &i in idx {
                v[self.labels[i]] += 1.0;
            }
            v.iter().map(|&c| (c / m) as f32).collect()
        } else {
            vec![(idx.iter().map(|&i| f64::from(self.y[i])).sum::<f64>() / m) as f32]
        }
    }

    fn is_pure(&self, idx: &[usize]) -> bool {
        if self.classify {
            idx.iter().all(|&i| self.labels[i] == self.labels[idx[0]])
        } else {
            idx.iter().all(|&i| self.y[i] == self.y[idx[0]])
        }
    }

    /// The best (feature, threshold, impurity gain) over the examined features.
    /// A split with zero gain is still taken (as in scikit-learn), which is what
    /// lets a tree learn XOR.
    fn best_split(&self, idx: &[usize]) -> Option<(usize, f32, f64)> {
        let m = idx.len();
        let mf = m as f64;
        let mut feats: Vec<usize> = (0..self.d).collect();
        let limit = if self.max_features > 0 && self.max_features < self.d {
            rng::with(|r| r.shuffle(&mut feats));
            self.max_features
        } else {
            self.d
        };
        // totals of the whole node
        let mut total_counts = vec![0.0f64; if self.classify { self.k } else { 0 }];
        let (mut total_s, mut total_sq) = (0.0f64, 0.0f64);
        let shift = if self.classify { 0.0 } else { idx.iter().map(|&i| f64::from(self.y[i])).sum::<f64>() / mf };
        if self.classify {
            for &i in idx {
                total_counts[self.labels[i]] += 1.0;
            }
        } else {
            for &i in idx {
                let v = f64::from(self.y[i]) - shift;
                total_s += v;
                total_sq += v * v;
            }
        }
        let parent_cost = if self.classify {
            mf - total_counts.iter().map(|c| c * c).sum::<f64>() / mf
        } else {
            total_sq - total_s * total_s / mf
        };
        let mut best: Option<(usize, f32)> = None;
        let mut best_cost = f64::INFINITY;
        let mut pairs: Vec<(f32, usize)> = Vec::with_capacity(m);
        for (examined, &f) in feats.iter().enumerate() {
            if examined >= limit && best.is_some() {
                break;
            }
            pairs.clear();
            pairs.extend(idx.iter().map(|&i| (self.x[i * self.d + f], i)));
            pairs.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            if pairs[0].0 == pairs[m - 1].0 {
                continue;
            }
            let mut left = vec![0.0f64; total_counts.len()];
            let mut right = total_counts.clone();
            let (mut sumsq_l, mut sumsq_r) = (0.0f64, total_counts.iter().map(|c| c * c).sum::<f64>());
            let (mut s_l, mut sq_l) = (0.0f64, 0.0f64);
            for i in 0..m - 1 {
                let row = pairs[i].1;
                if self.classify {
                    let c = self.labels[row];
                    sumsq_l += 2.0 * left[c] + 1.0;
                    left[c] += 1.0;
                    sumsq_r -= 2.0 * right[c] - 1.0;
                    right[c] -= 1.0;
                } else {
                    let v = f64::from(self.y[row]) - shift;
                    s_l += v;
                    sq_l += v * v;
                }
                if pairs[i].0 < pairs[i + 1].0 {
                    let nl = (i + 1) as f64;
                    let nr = (m - i - 1) as f64;
                    let cost = if self.classify {
                        mf - sumsq_l / nl - sumsq_r / nr
                    } else {
                        let (s_r, sq_r) = (total_s - s_l, total_sq - sq_l);
                        (sq_l - s_l * s_l / nl) + (sq_r - s_r * s_r / nr)
                    };
                    if cost < best_cost {
                        best_cost = cost;
                        let (lo, hi) = (pairs[i].0, pairs[i + 1].0);
                        let mid = lo + (hi - lo) / 2.0;
                        best = Some((f, if mid < hi { mid } else { lo }));
                    }
                }
            }
        }
        best.map(|(f, t)| (f, t, (parent_cost - best_cost).max(0.0)))
    }

    fn grow(&mut self, idx: Vec<usize>, depth: usize) -> usize {
        let id = self.nodes.len();
        let value = self.leaf_value(&idx);
        self.nodes.push(Node { feature: 0, threshold: 0.0, left: NO_CHILD, right: NO_CHILD, value });
        if depth >= self.max_depth || idx.len() < self.min_split.max(2) || self.is_pure(&idx) {
            return id;
        }
        let Some((f, thr, gain)) = self.best_split(&idx) else { return id };
        let (l, r): (Vec<usize>, Vec<usize>) = idx.iter().copied().partition(|&i| self.x[i * self.d + f] <= thr);
        if l.is_empty() || r.is_empty() {
            return id;
        }
        drop(idx);
        self.imp[f] += gain;
        let li = self.grow(l, depth + 1);
        let ri = self.grow(r, depth + 1);
        let node = &mut self.nodes[id];
        node.feature = f;
        node.threshold = thr;
        node.left = li;
        node.right = ri;
        id
    }
}

/// Grows one tree over the rows `idx` (repeats allowed, for bootstrap samples).
#[allow(clippy::too_many_arguments)]
fn grow_tree(
    x: &[f32],
    d: usize,
    y: &[f32],
    labels: &[usize],
    k: usize,
    classify: bool,
    idx: Vec<usize>,
    max_depth: usize,
    min_split: usize,
    max_features: usize,
) -> Tree {
    let mut g = Grower {
        x,
        d,
        y,
        labels,
        k,
        classify,
        max_depth: if max_depth == 0 { 256 } else { max_depth },
        min_split,
        max_features,
        imp: vec![0.0; d],
        nodes: Vec::new(),
    };
    g.grow(idx, 0);
    let total: f64 = g.imp.iter().sum();
    let importances = g.imp.iter().map(|&v| if total > 0.0 { (v / total) as f32 } else { 0.0 }).collect();
    Tree { nodes: g.nodes, importances }
}

/// A CART decision tree: Gini impurity for classification, squared error for regression.
#[derive(Clone, Debug)]
pub struct DecisionTree {
    tree: Tree,
    classify: bool,
    n_features: usize,
    n_classes: usize,
}

impl DecisionTree {
    /// `max_depth` 0 means no limit; `min_samples_split` is the smallest node that
    /// may still be split (at least 2).
    pub fn fit(x: &Tensor, y: &Tensor, max_depth: usize, min_samples_split: usize, classify: bool) -> Result<DecisionTree> {
        let (n, d) = check_xy_vec(x, y)?;
        let (labels, k) = if classify { to_classes(y)? } else { (Vec::new(), 0) };
        let tree = grow_tree(x.data(), d, y.data(), &labels, k, classify, (0..n).collect(), max_depth, min_samples_split, 0);
        Ok(DecisionTree { tree, classify, n_features: d, n_classes: k })
    }

    pub fn feature_importances(&self) -> Tensor {
        Tensor::from_vec(self.tree.importances.clone())
    }

    pub fn n_classes(&self) -> usize {
        self.n_classes
    }

    /// `[n, classes]` class fractions of the leaf each row lands in.
    pub fn predict_proba(&self, x: &Tensor) -> Result<Tensor> {
        if !self.classify {
            bail!("predict_proba needs a classifier; this decision tree is a regressor");
        }
        let n = check_cols(x, self.n_features)?;
        let d = self.n_features;
        let mut out = Vec::with_capacity(n * self.n_classes);
        for r in 0..n {
            out.extend_from_slice(self.tree.leaf(&x.data()[r * d..(r + 1) * d]));
        }
        Tensor::new(&[n, self.n_classes], out)
    }

    pub fn predict(&self, x: &Tensor) -> Result<Tensor> {
        if self.classify {
            return argmax_rows(&self.predict_proba(x)?);
        }
        let n = check_cols(x, self.n_features)?;
        let d = self.n_features;
        Ok(Tensor::from_vec((0..n).map(|r| self.tree.leaf(&x.data()[r * d..(r + 1) * d])[0]).collect()))
    }
}

/// Many trees on bootstrap samples with random feature subsets, averaged.
#[derive(Clone, Debug)]
pub struct RandomForest {
    trees: Vec<Tree>,
    classify: bool,
    n_features: usize,
    n_classes: usize,
}

impl RandomForest {
    /// `max_features` is how many features each split may look at; 0 picks the
    /// square root of the feature count for classifiers and a third for regressors.
    /// `max_depth` 0 means no limit.
    pub fn fit(
        x: &Tensor,
        y: &Tensor,
        n_trees: usize,
        max_depth: usize,
        max_features: usize,
        classify: bool,
    ) -> Result<RandomForest> {
        let (n, d) = check_xy_vec(x, y)?;
        if n_trees == 0 {
            bail!("a forest needs at least 1 tree");
        }
        let (labels, k) = if classify { to_classes(y)? } else { (Vec::new(), 0) };
        let mf = if max_features > 0 {
            max_features.min(d)
        } else if classify {
            ((d as f64).sqrt() as usize).clamp(1, d)
        } else {
            (d / 3).clamp(1, d)
        };
        let mut trees = Vec::with_capacity(n_trees);
        for _ in 0..n_trees {
            let idx: Vec<usize> = rng::with(|r| (0..n).map(|_| r.below(n)).collect());
            trees.push(grow_tree(x.data(), d, y.data(), &labels, k, classify, idx, max_depth, 2, mf));
        }
        Ok(RandomForest { trees, classify, n_features: d, n_classes: k })
    }

    pub fn n_classes(&self) -> usize {
        self.n_classes
    }

    /// Importances averaged over the trees, summing to 1.
    pub fn feature_importances(&self) -> Tensor {
        let mut v = vec![0.0f32; self.n_features];
        for t in &self.trees {
            for (a, b) in v.iter_mut().zip(&t.importances) {
                *a += b / self.trees.len() as f32;
            }
        }
        let s: f32 = v.iter().sum();
        if s > 0.0 {
            v.iter_mut().for_each(|a| *a /= s);
        }
        Tensor::from_vec(v)
    }

    /// `[n, classes]` probabilities averaged over the trees.
    pub fn predict_proba(&self, x: &Tensor) -> Result<Tensor> {
        if !self.classify {
            bail!("predict_proba needs a classifier; this random forest is a regressor");
        }
        let n = check_cols(x, self.n_features)?;
        let (d, k) = (self.n_features, self.n_classes);
        let mut out = vec![0.0f32; n * k];
        let inv = 1.0 / self.trees.len() as f32;
        for r in 0..n {
            let row = &x.data()[r * d..(r + 1) * d];
            for t in &self.trees {
                for (o, &p) in out[r * k..(r + 1) * k].iter_mut().zip(t.leaf(row)) {
                    *o += p * inv;
                }
            }
        }
        Tensor::new(&[n, k], out)
    }

    pub fn predict(&self, x: &Tensor) -> Result<Tensor> {
        if self.classify {
            return argmax_rows(&self.predict_proba(x)?);
        }
        let n = check_cols(x, self.n_features)?;
        let d = self.n_features;
        let inv = 1.0 / self.trees.len() as f32;
        Ok(Tensor::from_vec(
            (0..n)
                .map(|r| {
                    let row = &x.data()[r * d..(r + 1) * d];
                    self.trees.iter().map(|t| t.leaf(row)[0] * inv).sum()
                })
                .collect(),
        ))
    }
}

// ================================================================== scalers

/// Shifts each column to mean 0 and scales it to standard deviation 1.
#[derive(Clone, Debug)]
pub struct StandardScaler {
    mean: Tensor,
    scale: Tensor,
}

impl StandardScaler {
    /// Uses the population standard deviation; a column that never changes gets scale 1.
    pub fn fit(x: &Tensor) -> Result<StandardScaler> {
        let (_, d) = dims2(x, "X")?;
        let (mean, std) = mean_std(x);
        let scale: Vec<f64> = std.iter().map(|&s| if s > 1e-12 { s } else { 1.0 }).collect();
        Ok(StandardScaler { mean: to_f32_tensor(&[d], &mean)?, scale: to_f32_tensor(&[d], &scale)? })
    }

    pub fn transform(&self, x: &Tensor) -> Result<Tensor> {
        check_cols(x, self.mean.numel())?;
        x.sub(&self.mean)?.div(&self.scale)
    }

    pub fn inverse_transform(&self, x: &Tensor) -> Result<Tensor> {
        check_cols(x, self.mean.numel())?;
        x.mul(&self.scale)?.add(&self.mean)
    }
}

/// Maps each column linearly onto the range `[lo, hi]`.
#[derive(Clone, Debug)]
pub struct MinMaxScaler {
    /// `x * scale + min` is the transformed value
    scale: Tensor,
    min: Tensor,
}

impl MinMaxScaler {
    /// The smallest value of each column becomes `lo`, the largest `hi`; a column
    /// that never changes maps to `lo`.
    pub fn fit(x: &Tensor, lo: f32, hi: f32) -> Result<MinMaxScaler> {
        let (n, d) = dims2(x, "X")?;
        if hi <= lo || hi.is_nan() || lo.is_nan() {
            bail!("the target range needs hi above lo, got {lo} to {hi}");
        }
        let mut scale = vec![0.0f64; d];
        let mut min = vec![0.0f64; d];
        for j in 0..d {
            let col = (0..n).map(|r| f64::from(x.data()[r * d + j]));
            let (cmin, cmax) = col.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            let range = if cmax - cmin > 1e-12 { cmax - cmin } else { 1.0 };
            scale[j] = (f64::from(hi) - f64::from(lo)) / range;
            min[j] = f64::from(lo) - cmin * scale[j];
        }
        Ok(MinMaxScaler { scale: to_f32_tensor(&[d], &scale)?, min: to_f32_tensor(&[d], &min)? })
    }

    pub fn transform(&self, x: &Tensor) -> Result<Tensor> {
        check_cols(x, self.scale.numel())?;
        x.mul(&self.scale)?.add(&self.min)
    }

    pub fn inverse_transform(&self, x: &Tensor) -> Result<Tensor> {
        check_cols(x, self.scale.numel())?;
        x.sub(&self.min)?.div(&self.scale)
    }
}

// ================================================================ Model enum

/// Any fitted model, so a caller can keep them all in one table.
#[derive(Clone, Debug)]
pub enum Model {
    LinearRegression(LinearRegression),
    Ridge(Ridge),
    LogisticRegression(LogisticRegression),
    Knn(Knn),
    KMeans(KMeans),
    Pca(Pca),
    GaussianNb(GaussianNb),
    DecisionTree(DecisionTree),
    RandomForest(RandomForest),
    StandardScaler(StandardScaler),
    MinMaxScaler(MinMaxScaler),
}

impl Model {
    /// The model's type name, such as `"LinearRegression"`.
    pub fn kind(&self) -> &'static str {
        match self {
            Model::LinearRegression(_) => "LinearRegression",
            Model::Ridge(_) => "Ridge",
            Model::LogisticRegression(_) => "LogisticRegression",
            Model::Knn(_) => "Knn",
            Model::KMeans(_) => "KMeans",
            Model::Pca(_) => "Pca",
            Model::GaussianNb(_) => "GaussianNb",
            Model::DecisionTree(_) => "DecisionTree",
            Model::RandomForest(_) => "RandomForest",
            Model::StandardScaler(_) => "StandardScaler",
            Model::MinMaxScaler(_) => "MinMaxScaler",
        }
    }

    /// Values for regressors, class numbers for classifiers, cluster numbers for
    /// k-means. Scalers and PCA have no prediction: use `transform`.
    pub fn predict(&self, x: &Tensor) -> Result<Tensor> {
        match self {
            Model::LinearRegression(m) => m.predict(x),
            Model::Ridge(m) => m.predict(x),
            Model::LogisticRegression(m) => m.predict(x),
            Model::Knn(m) => m.predict(x),
            Model::KMeans(m) => m.predict(x),
            Model::GaussianNb(m) => m.predict(x),
            Model::DecisionTree(m) => m.predict(x),
            Model::RandomForest(m) => m.predict(x),
            Model::Pca(_) | Model::StandardScaler(_) | Model::MinMaxScaler(_) => {
                bail!("a {} has no predict; use transform", self.kind())
            }
        }
    }

    /// `[n, classes]` class probabilities.
    pub fn predict_proba(&self, x: &Tensor) -> Result<Tensor> {
        match self {
            Model::LogisticRegression(m) => m.predict_proba(x),
            Model::Knn(m) => m.predict_proba(x),
            Model::GaussianNb(m) => m.predict_proba(x),
            Model::DecisionTree(m) => m.predict_proba(x),
            Model::RandomForest(m) => m.predict_proba(x),
            _ => bail!("a {} has no class probabilities", self.kind()),
        }
    }

    /// Scalers and PCA: the transformed data. KMeans: distances to the centroids.
    pub fn transform(&self, x: &Tensor) -> Result<Tensor> {
        match self {
            Model::StandardScaler(m) => m.transform(x),
            Model::MinMaxScaler(m) => m.transform(x),
            Model::Pca(m) => m.transform(x),
            Model::KMeans(m) => m.transform(x),
            _ => bail!("a {} has no transform; use predict", self.kind()),
        }
    }

    /// Undoes `transform` for scalers and PCA.
    pub fn inverse_transform(&self, x: &Tensor) -> Result<Tensor> {
        match self {
            Model::StandardScaler(m) => m.inverse_transform(x),
            Model::MinMaxScaler(m) => m.inverse_transform(x),
            Model::Pca(m) => m.inverse_transform(x),
            _ => bail!("a {} has no inverse_transform", self.kind()),
        }
    }

    /// Learned values by name, for inspection.
    pub fn params(&self) -> Vec<(String, Tensor)> {
        let named = |items: Vec<(&str, Tensor)>| items.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        match self {
            Model::LinearRegression(m) => linear_params(&m.coef, &m.intercept, m.multi),
            Model::Ridge(m) => linear_params(&m.coef, &m.intercept, m.multi),
            Model::LogisticRegression(m) => named(vec![("coef", m.coef.clone()), ("intercept", m.intercept.clone())]),
            Model::Knn(m) => named(vec![("k", Tensor::scalar(m.k as f32)), ("train_x", m.train.clone())]),
            Model::KMeans(m) => named(vec![
                ("centroids", m.centroids.clone()),
                ("inertia", Tensor::scalar(m.inertia)),
                ("n_iter", Tensor::scalar(m.n_iter as f32)),
            ]),
            Model::Pca(m) => named(vec![
                ("components", m.components.clone()),
                ("explained_variance", m.explained_variance.clone()),
                ("explained_variance_ratio", m.explained_variance_ratio.clone()),
                ("mean", m.mean.clone()),
            ]),
            Model::GaussianNb(m) => {
                named(vec![("class_prior", m.prior.clone()), ("theta", m.theta.clone()), ("var", m.var.clone())])
            }
            Model::DecisionTree(m) => named(vec![("feature_importances", m.feature_importances())]),
            Model::RandomForest(m) => named(vec![("feature_importances", m.feature_importances())]),
            Model::StandardScaler(m) => named(vec![("mean", m.mean.clone()), ("scale", m.scale.clone())]),
            Model::MinMaxScaler(m) => named(vec![("scale", m.scale.clone()), ("min", m.min.clone())]),
        }
    }

    /// Accuracy for classifiers, R^2 for regressors, negative inertia for k-means.
    pub fn score(&self, x: &Tensor, y: &Tensor) -> Result<f32> {
        match self {
            Model::LinearRegression(_) | Model::Ridge(_) => r2_score(y, &self.predict(x)?),
            Model::Knn(m) if !m.classify => r2_score(y, &self.predict(x)?),
            Model::DecisionTree(m) if !m.classify => r2_score(y, &self.predict(x)?),
            Model::RandomForest(m) if !m.classify => r2_score(y, &self.predict(x)?),
            Model::LogisticRegression(_)
            | Model::Knn(_)
            | Model::GaussianNb(_)
            | Model::DecisionTree(_)
            | Model::RandomForest(_) => accuracy(y, &self.predict(x)?),
            Model::KMeans(m) => m.score(x),
            Model::Pca(_) | Model::StandardScaler(_) | Model::MinMaxScaler(_) => {
                bail!("a {} has no score", self.kind())
            }
        }
    }
}

// ============================================================ splitting, folds

/// Splits rows into training and test parts: `(x_train, x_test, y_train, y_test)`.
/// The test part has `ceil(test_fraction * n)` rows. Without `shuffle` the last
/// rows are the test rows; with it the rows are drawn at random (seed with
/// `rng::seed` for repeatable splits). `x` and `y` rows stay paired.
pub fn train_test_split(
    x: &Tensor,
    y: &Tensor,
    test_fraction: f32,
    shuffle: bool,
) -> Result<(Tensor, Tensor, Tensor, Tensor)> {
    if x.ndim() == 0 {
        bail!("X must have at least one axis");
    }
    let n = x.shape()[0];
    let m = rows_of(y);
    if m != n {
        bail!("X has {n} rows but y has {m} values");
    }
    if !(test_fraction > 0.0 && test_fraction < 1.0) {
        bail!("test fraction must be between 0 and 1, got {test_fraction}");
    }
    if n < 2 {
        bail!("need at least 2 rows to split, got {n}");
    }
    let n_test = ((f64::from(test_fraction) * n as f64 - 1e-4).ceil() as usize).clamp(1, n - 1);
    let mut order: Vec<usize> = (0..n).collect();
    if shuffle {
        rng::with(|r| r.shuffle(&mut order));
    }
    let (train, test) = order.split_at(n - n_test);
    Ok((x.index_select(0, train)?, x.index_select(0, test)?, y.index_select(0, train)?, y.index_select(0, test)?))
}

/// Scores a model with k-fold cross validation. `kind_fn` fits a fresh model on
/// the training part of each fold; the score is `Model::score` on the held-out
/// fold. Rows are shuffled once before folding (seed `rng::seed` to repeat it).
pub fn cross_val_score(
    kind_fn: impl Fn(&Tensor, &Tensor) -> Result<Model>,
    x: &Tensor,
    y: &Tensor,
    folds: usize,
) -> Result<Vec<f32>> {
    let (n, _) = check_xy(x, y)?;
    if folds < 2 || folds > n {
        bail!("folds must be between 2 and the number of rows ({n}), got {folds}");
    }
    let mut order: Vec<usize> = (0..n).collect();
    rng::with(|r| r.shuffle(&mut order));
    let mut scores = Vec::with_capacity(folds);
    let mut start = 0;
    for f in 0..folds {
        let size = n / folds + usize::from(f < n % folds);
        let test = &order[start..start + size];
        let train: Vec<usize> = order[..start].iter().chain(&order[start + size..]).copied().collect();
        start += size;
        let model = kind_fn(&x.index_select(0, &train)?, &y.index_select(0, &train)?)?;
        scores.push(model.score(&x.index_select(0, test)?, &y.index_select(0, test)?)?);
    }
    Ok(scores)
}

// ===================================================================== metrics

fn same_len(a: &Tensor, b: &Tensor, an: &str, bn: &str) -> Result<()> {
    if a.numel() != b.numel() {
        bail!("{an} has {} values but {bn} has {}", a.numel(), b.numel());
    }
    if a.numel() == 0 {
        bail!("{an} is empty");
    }
    Ok(())
}

/// Fraction of predictions equal to the true class.
pub fn accuracy(y_true: &Tensor, y_pred: &Tensor) -> Result<f32> {
    same_len(y_true, y_pred, "y_true", "y_pred")?;
    let hits = y_true.data().iter().zip(y_pred.data()).filter(|(a, b)| (**a - **b).abs() < 0.5).count();
    Ok(hits as f32 / y_true.numel() as f32)
}

/// Precision, recall and F1. `average` is `"macro"` (plain mean over classes),
/// `"micro"` (pool all counts) or `"weighted"` (mean weighted by class size).
/// Classes that never occur in either list are left out; 0/0 counts as 0.
pub fn precision_recall_f1(y_true: &Tensor, y_pred: &Tensor, average: &str) -> Result<(f32, f32, f32)> {
    same_len(y_true, y_pred, "y_true", "y_pred")?;
    let mode = average.trim().to_ascii_lowercase();
    if !matches!(mode.as_str(), "macro" | "micro" | "weighted") {
        bail!("average must be \"macro\", \"micro\" or \"weighted\", got \"{average}\"");
    }
    let (t, kt) = to_classes(y_true)?;
    let (p, kp) = to_classes(y_pred)?;
    let k = kt.max(kp);
    let (mut tp, mut fp, mut fneg) = (vec![0.0f64; k], vec![0.0f64; k], vec![0.0f64; k]);
    for (&a, &b) in t.iter().zip(&p) {
        if a == b {
            tp[a] += 1.0;
        } else {
            fneg[a] += 1.0;
            fp[b] += 1.0;
        }
    }
    let ratio = |a: f64, b: f64| if b > 0.0 { a / b } else { 0.0 };
    let f1_of = |p: f64, r: f64| if p + r > 0.0 { 2.0 * p * r / (p + r) } else { 0.0 };
    if mode == "micro" {
        let (a, b, c) = (tp.iter().sum::<f64>(), fp.iter().sum::<f64>(), fneg.iter().sum::<f64>());
        let (pr, re) = (ratio(a, a + b), ratio(a, a + c));
        return Ok((pr as f32, re as f32, f1_of(pr, re) as f32));
    }
    let (mut sp, mut sr, mut sf, mut sw) = (0.0, 0.0, 0.0, 0.0);
    for c in 0..k {
        let support = tp[c] + fneg[c];
        if support == 0.0 && fp[c] == 0.0 {
            continue;
        }
        let w = if mode == "weighted" { support } else { 1.0 };
        let (pr, re) = (ratio(tp[c], tp[c] + fp[c]), ratio(tp[c], support));
        sp += w * pr;
        sr += w * re;
        sf += w * f1_of(pr, re);
        sw += w;
    }
    if sw == 0.0 {
        return Ok((0.0, 0.0, 0.0));
    }
    Ok(((sp / sw) as f32, (sr / sw) as f32, (sf / sw) as f32))
}

/// Counts of (true class = row, predicted class = column). `n_classes` 0 uses the
/// largest class number found plus one.
pub fn confusion_matrix(y_true: &Tensor, y_pred: &Tensor, n_classes: usize) -> Result<Tensor> {
    same_len(y_true, y_pred, "y_true", "y_pred")?;
    let (t, kt) = to_classes(y_true)?;
    let (p, kp) = to_classes(y_pred)?;
    let k = if n_classes == 0 { kt.max(kp) } else { n_classes };
    if kt.max(kp) > k {
        bail!("class {} does not fit in {k} classes", kt.max(kp) - 1);
    }
    let mut out = vec![0.0f32; k * k];
    for (&a, &b) in t.iter().zip(&p) {
        out[a * k + b] += 1.0;
    }
    Tensor::new(&[k, k], out)
}

/// Mean of the squared errors.
pub fn mse(y_true: &Tensor, y_pred: &Tensor) -> Result<f32> {
    same_len(y_true, y_pred, "y_true", "y_pred")?;
    let s: f64 = y_true.data().iter().zip(y_pred.data()).map(|(&a, &b)| f64::from(a - b).powi(2)).sum();
    Ok((s / y_true.numel() as f64) as f32)
}

pub fn rmse(y_true: &Tensor, y_pred: &Tensor) -> Result<f32> {
    Ok(mse(y_true, y_pred)?.sqrt())
}

/// Mean of the absolute errors.
pub fn mae(y_true: &Tensor, y_pred: &Tensor) -> Result<f32> {
    same_len(y_true, y_pred, "y_true", "y_pred")?;
    let s: f64 = y_true.data().iter().zip(y_pred.data()).map(|(&a, &b)| f64::from(a - b).abs()).sum();
    Ok((s / y_true.numel() as f64) as f32)
}

/// Coefficient of determination. For `[n, outputs]` data the per-column scores
/// are averaged. A constant target scores 1 if predicted exactly, otherwise 0.
pub fn r2_score(y_true: &Tensor, y_pred: &Tensor) -> Result<f32> {
    same_len(y_true, y_pred, "y_true", "y_pred")?;
    let cols = if y_true.ndim() == 2 { y_true.shape()[1] } else { 1 };
    let n = y_true.numel() / cols;
    let mut total = 0.0f64;
    for c in 0..cols {
        let t = |i: usize| f64::from(y_true.data()[i * cols + c]);
        let p = |i: usize| f64::from(y_pred.data()[i * cols + c]);
        let mean = (0..n).map(t).sum::<f64>() / n as f64;
        let ss_tot: f64 = (0..n).map(|i| (t(i) - mean).powi(2)).sum();
        let ss_res: f64 = (0..n).map(|i| (t(i) - p(i)).powi(2)).sum();
        total += if ss_tot > 0.0 {
            1.0 - ss_res / ss_tot
        } else if ss_res == 0.0 {
            1.0
        } else {
            0.0
        };
    }
    Ok((total / cols as f64) as f32)
}

/// Mean negative log of the probability given to the true class. `proba` is
/// `[n, classes]`, or `[n]` holding the chance of class 1 (binary).
pub fn log_loss(y_true: &Tensor, proba: &Tensor) -> Result<f32> {
    let (labels, _) = to_classes(y_true)?;
    let n = labels.len();
    let p_of = |i: usize| -> Result<f64> {
        if proba.ndim() == 1 {
            let p = f64::from(proba.data()[i]);
            return match labels[i] {
                0 => Ok(1.0 - p),
                1 => Ok(p),
                c => bail!("a 1-D probability list only works for classes 0 and 1, found class {c}"),
            };
        }
        let k = proba.shape()[1];
        if labels[i] >= k {
            bail!("class {} does not fit in {k} probability columns", labels[i]);
        }
        Ok(f64::from(proba.data()[i * k + labels[i]]))
    };
    let rows = if proba.ndim() == 0 { 0 } else { proba.shape()[0] };
    if proba.ndim() > 2 || rows != n {
        bail!("y_true has {n} values but proba has shape {}", fmt_shape(proba.shape()));
    }
    let mut s = 0.0;
    for i in 0..n {
        s -= p_of(i)?.clamp(1e-15, 1.0).ln();
    }
    Ok((s / n as f64) as f32)
}

/// Area under the ROC curve for a binary problem: the chance that a random
/// positive row scores above a random negative one (ties count half).
/// `y_true01` holds 0 and 1; `scores` are any values where higher means class 1.
pub fn roc_auc(y_true01: &Tensor, scores: &Tensor) -> Result<f32> {
    same_len(y_true01, scores, "y_true", "scores")?;
    let n = y_true01.numel();
    let mut pos = 0.0f64;
    for &v in y_true01.data() {
        if v == 1.0 {
            pos += 1.0;
        } else if v != 0.0 {
            bail!("roc_auc needs labels 0 and 1, found {v}");
        }
    }
    let neg = n as f64 - pos;
    if pos == 0.0 || neg == 0.0 {
        bail!("roc_auc needs both classes in y_true");
    }
    let s = scores.data();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| s[a].total_cmp(&s[b]));
    let mut rank_sum = 0.0f64;
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && s[order[j + 1]] == s[order[i]] {
            j += 1;
        }
        let avg_rank = (i + j) as f64 / 2.0 + 1.0;
        for &o in &order[i..=j] {
            if y_true01.data()[o] == 1.0 {
                rank_sum += avg_rank;
            }
        }
        i = j + 1;
    }
    Ok(((rank_sum - pos * (pos + 1.0) / 2.0) / (pos * neg)) as f32)
}

// ====================================================================== tests

#[cfg(test)]
mod tests {
    use super::*;

    fn t(text: &str) -> Tensor {
        Tensor::parse(text).unwrap()
    }

    /// Gaussian blobs around `centers`: `(x [n, 2], y [n])`.
    fn blobs(centers: &[[f32; 2]], per: usize, spread: f32) -> (Tensor, Tensor) {
        let mut x = Vec::new();
        let mut y = Vec::new();
        for (c, ctr) in centers.iter().enumerate() {
            for _ in 0..per {
                let (a, b) = rng::with(|r| (r.normal(), r.normal()));
                x.push(ctr[0] + spread * a);
                x.push(ctr[1] + spread * b);
                y.push(c as f32);
            }
        }
        (Tensor::new(&[centers.len() * per, 2], x).unwrap(), Tensor::from_vec(y))
    }

    fn close(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn linear_regression_recovers_a_plane() {
        rng::seed(1);
        let x = Tensor::rand(&[50, 2]).mul_scalar(10.0);
        let y: Vec<f32> = (0..50).map(|i| 3.0 * x.data()[i * 2] - 2.0 * x.data()[i * 2 + 1] + 5.0).collect();
        let y = Tensor::from_vec(y);
        let m = Model::LinearRegression(LinearRegression::fit(&x, &y).unwrap());
        let p = m.params();
        assert_eq!(p[0].0, "coef");
        assert!(close(p[0].1.data()[0], 3.0, 1e-3), "{:?}", p[0].1);
        assert!(close(p[0].1.data()[1], -2.0, 1e-3));
        assert!(close(p[1].1.item().unwrap(), 5.0, 1e-3));
        assert!(m.score(&x, &y).unwrap() > 0.99999);
    }

    #[test]
    fn linear_regression_handles_several_outputs_and_duplicate_columns() {
        rng::seed(2);
        let a = Tensor::rand(&[40, 1]).mul_scalar(5.0);
        let x = Tensor::concat(&[&a, &a], 1).unwrap(); // two identical columns
        let y1: Vec<f32> = a.data().iter().map(|v| 2.0 * v + 1.0).collect();
        let y = Tensor::new(&[40, 2], y1.iter().flat_map(|&v| [v, -v]).collect()).unwrap();
        let m = LinearRegression::fit(&x, &y).unwrap();
        let pred = m.predict(&x).unwrap();
        assert_eq!(pred.shape(), &[40, 2]);
        assert!(r2_score(&y, &pred).unwrap() > 0.9999);
    }

    #[test]
    fn mismatched_rows_give_a_clear_error() {
        let e = LinearRegression::fit(&Tensor::zeros(&[10, 2]), &Tensor::zeros(&[9])).unwrap_err();
        assert_eq!(e.0, "X has 10 rows but y has 9 values");
    }

    #[test]
    fn ridge_shrinks_coefficients() {
        rng::seed(3);
        let x = Tensor::rand(&[30, 2]).mul_scalar(4.0);
        let y: Vec<f32> = (0..30).map(|i| 3.0 * x.data()[i * 2] - 2.0 * x.data()[i * 2 + 1] + 5.0).collect();
        let y = Tensor::from_vec(y);
        let norm = |m: &Model| m.params()[0].1.data().iter().map(|v| v * v).sum::<f32>();
        let ols = Model::Ridge(Ridge::fit(&x, &y, 0.0).unwrap());
        let r = Model::Ridge(Ridge::fit(&x, &y, 50.0).unwrap());
        assert!(norm(&r) < norm(&ols) * 0.9, "{} vs {}", norm(&r), norm(&ols));
        assert!(Ridge::fit(&x, &y, -1.0).is_err());
    }

    #[test]
    fn logistic_regression_separates_two_blobs() {
        rng::seed(4);
        let (x, y) = blobs(&[[0.0, 0.0], [6.0, 6.0]], 60, 1.0);
        let m = Model::LogisticRegression(LogisticRegression::fit(&x, &y, 0.1, 300, 0.0).unwrap());
        assert!(m.score(&x, &y).unwrap() > 0.95);
        let p = m.predict_proba(&x).unwrap();
        assert_eq!(p.shape(), &[120, 2]);
        assert!(close(p.data()[0] + p.data()[1], 1.0, 1e-5));
    }

    #[test]
    fn logistic_regression_handles_three_blobs_on_any_scale() {
        rng::seed(5);
        let (x, y) = blobs(&[[0.0, 0.0], [800.0, 0.0], [400.0, 700.0]], 50, 80.0);
        let m = Model::LogisticRegression(LogisticRegression::fit(&x, &y, 0.1, 400, 0.0).unwrap());
        assert!(m.score(&x, &y).unwrap() > 0.95);
    }

    #[test]
    fn knn_on_a_toy_set() {
        let x = t("[[0, 0], [0, 1], [1, 0], [10, 10], [10, 11], [11, 10]]");
        let y = t("[0, 0, 0, 1, 1, 1]");
        let m = Model::Knn(Knn::fit(&x, &y, 3, true).unwrap());
        let q = t("[[1, 1], [9, 9], [5.5, 5.5]]");
        let p = m.predict(&q).unwrap();
        assert_eq!(&p.data()[..2], &[0.0, 1.0]);
        let pr = m.predict_proba(&q).unwrap();
        assert_eq!(pr.shape(), &[3, 2]);
        assert_eq!(&pr.data()[..2], &[1.0, 0.0]);
        assert!(close(pr.data()[2] + pr.data()[3], 1.0, 1e-6));
        assert_eq!(m.score(&x, &y).unwrap(), 1.0);
        // regression: mean of the two nearest of 0..4
        let xr = t("[[0], [1], [2], [3], [4]]");
        let r = Knn::fit(&xr, &t("[0, 1, 2, 3, 4]"), 2, false).unwrap();
        assert!(close(r.predict(&t("[[1.4]]")).unwrap().data()[0], 1.5, 1e-5));
        assert!(Knn::fit(&xr, &t("[0, 1, 2, 3, 4]"), 9, true).is_err());
    }

    #[test]
    fn kmeans_finds_three_clusters() {
        rng::seed(6);
        let centers = [[0.0, 0.0], [10.0, 0.0], [5.0, 9.0]];
        let (x, _) = blobs(&centers, 40, 0.5);
        let m = KMeans::fit(&x, 3, 100, 5).unwrap();
        let c = m.centroids.data();
        for ctr in &centers {
            let near = (0..3).any(|j| close(c[j * 2], ctr[0], 0.4) && close(c[j * 2 + 1], ctr[1], 0.4));
            assert!(near, "no centroid near {ctr:?}: {c:?}");
        }
        let labels = m.predict(&x).unwrap();
        assert_eq!(labels.numel(), 120);
        let dist = m.transform(&x).unwrap();
        assert_eq!(dist.shape(), &[120, 3]);
        assert!(m.inertia > 0.0 && m.inertia < 120.0 * 2.0);
        assert!(m.score(&x).unwrap() < 0.0);
    }

    #[test]
    fn jacobi_matches_a_known_matrix() {
        // eigenvalues of the 1-2-1 matrix are 2 + sqrt 2, 2 and 2 - sqrt 2
        let a = [2.0, -1.0, 0.0, -1.0, 2.0, -1.0, 0.0, -1.0, 2.0];
        let (vals, vecs) = symmetric_eigen(&a, 3);
        let s2 = 2.0f64.sqrt();
        assert!((vals[0] - (2.0 + s2)).abs() < 1e-12);
        assert!((vals[1] - 2.0).abs() < 1e-12);
        assert!((vals[2] - (2.0 - s2)).abs() < 1e-12);
        for i in 0..3 {
            for r in 0..3 {
                let av: f64 = (0..3).map(|c| a[r * 3 + c] * vecs[i * 3 + c]).sum();
                assert!((av - vals[i] * vecs[i * 3 + r]).abs() < 1e-10);
            }
        }
    }

    #[test]
    fn pca_finds_the_stretched_direction() {
        rng::seed(7);
        let mut data = Vec::new();
        for _ in 0..200 {
            let (a, b) = rng::with(|r| (r.normal() * 3.0, r.normal() * 0.3));
            data.push((a + b) / 2.0f32.sqrt());
            data.push((a - b) / 2.0f32.sqrt());
        }
        let x = Tensor::new(&[200, 2], data).unwrap();
        let m = Model::Pca(Pca::fit(&x, 2).unwrap());
        let p = m.params();
        let comps = &p.iter().find(|(k, _)| k == "components").unwrap().1;
        let h = 1.0 / 2.0f32.sqrt();
        assert!(close(comps.data()[0], h, 0.05) && close(comps.data()[1], h, 0.05), "{comps:?}");
        let ratio = &p.iter().find(|(k, _)| k == "explained_variance_ratio").unwrap().1;
        assert!(ratio.sum() <= 1.0 + 1e-5 && ratio.data()[0] > 0.95);
        let z = m.transform(&x).unwrap();
        let back = m.inverse_transform(&z).unwrap();
        assert!(back.sub(&x).unwrap().map(f32::abs).max() < 1e-4);
        let one = Pca::fit(&x, 1).unwrap();
        assert_eq!(one.transform(&x).unwrap().shape(), &[200, 1]);
        assert!(Pca::fit(&x, 3).is_err());
    }

    #[test]
    fn gaussian_nb_on_blobs() {
        rng::seed(8);
        let (x, y) = blobs(&[[0.0, 0.0], [5.0, 5.0], [0.0, 8.0]], 50, 1.0);
        let m = Model::GaussianNb(GaussianNb::fit(&x, &y).unwrap());
        assert!(m.score(&x, &y).unwrap() > 0.95);
        let p = m.params();
        assert_eq!(p.iter().find(|(k, _)| k == "theta").unwrap().1.shape(), &[3, 2]);
        let pr = m.predict_proba(&x).unwrap();
        assert!(close(pr.data()[0] + pr.data()[1] + pr.data()[2], 1.0, 1e-5));
    }

    #[test]
    fn decision_tree_fits_xor_at_depth_two() {
        let x = t("[[0, 0], [0, 1], [1, 0], [1, 1]]");
        let y = t("[0, 1, 1, 0]");
        let m = Model::DecisionTree(DecisionTree::fit(&x, &y, 2, 2, true).unwrap());
        assert_eq!(m.score(&x, &y).unwrap(), 1.0);
        let shallow = DecisionTree::fit(&x, &y, 1, 2, true).unwrap();
        assert!(Model::DecisionTree(shallow).score(&x, &y).unwrap() < 1.0);
    }

    #[test]
    fn decision_tree_regression_and_importances() {
        // y depends on feature 0 only
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        for i in 0..40 {
            xs.push(i as f32);
            xs.push((i * 7 % 5) as f32);
            ys.push(if i < 20 { 1.0 } else { 9.0 });
        }
        let x = Tensor::new(&[40, 2], xs).unwrap();
        let y = Tensor::from_vec(ys);
        let m = Model::DecisionTree(DecisionTree::fit(&x, &y, 3, 2, false).unwrap());
        assert!(m.score(&x, &y).unwrap() > 0.999);
        let imp = &m.params()[0].1;
        assert!(imp.data()[0] > 0.99);
    }

    #[test]
    fn random_forest_on_blobs() {
        rng::seed(9);
        let (x, y) = blobs(&[[0.0, 0.0], [4.0, 4.0], [0.0, 6.0]], 60, 1.0);
        let m = Model::RandomForest(RandomForest::fit(&x, &y, 25, 6, 0, true).unwrap());
        assert!(m.score(&x, &y).unwrap() > 0.9);
        let p = m.predict_proba(&x).unwrap();
        assert!(close(p.data()[0] + p.data()[1] + p.data()[2], 1.0, 1e-4));
        let fi = &m.params()[0].1;
        assert!(close(fi.sum(), 1.0, 1e-4));
        let reg = RandomForest::fit(&x, &y, 10, 4, 0, false).unwrap();
        assert_eq!(reg.predict(&x).unwrap().numel(), 180);
    }

    #[test]
    fn scalers_round_trip() {
        rng::seed(10);
        let x = Tensor::randn(&[50, 3]).mul_scalar(4.0).add_scalar(10.0);
        let s = Model::StandardScaler(StandardScaler::fit(&x).unwrap());
        let z = s.transform(&x).unwrap();
        let mean = z.mean_axis(0, false).unwrap();
        let var = z.var_axis(0, false, 0).unwrap();
        assert!(mean.map(f32::abs).max() < 1e-4);
        assert!(var.sub(&Tensor::ones(&[3])).unwrap().map(f32::abs).max() < 1e-3);
        assert!(s.inverse_transform(&z).unwrap().sub(&x).unwrap().map(f32::abs).max() < 1e-3);
        let mm = Model::MinMaxScaler(MinMaxScaler::fit(&x, -1.0, 1.0).unwrap());
        let w = mm.transform(&x).unwrap();
        assert!(close(w.min(), -1.0, 1e-5) && close(w.max(), 1.0, 1e-5));
        assert!(mm.inverse_transform(&w).unwrap().sub(&x).unwrap().map(f32::abs).max() < 1e-3);
        // a constant column does not divide by zero
        let c = StandardScaler::fit(&t("[[1, 5], [2, 5], [3, 5]]")).unwrap();
        assert!(c.transform(&t("[[2, 5]]")).unwrap().data().iter().all(|v| v.is_finite()));
        assert!(s.predict(&x).is_err());
    }

    #[test]
    fn metrics_match_hand_computed_values() {
        let yt = t("[0, 1, 2, 0, 1, 2]");
        let yp = t("[0, 2, 1, 0, 0, 2]");
        assert!(close(accuracy(&yt, &yp).unwrap(), 0.5, 1e-6));
        let cm = confusion_matrix(&yt, &yp, 0).unwrap();
        assert_eq!(cm.data(), &[2.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0]);
        let (p, r, f) = precision_recall_f1(&yt, &yp, "macro").unwrap();
        assert!(close(p, 0.388_889, 1e-5) && close(r, 0.5, 1e-6) && close(f, 0.433_333, 1e-5), "{p} {r} {f}");
        let (p, r, f) = precision_recall_f1(&yt, &yp, "micro").unwrap();
        assert!(close(p, 0.5, 1e-6) && close(r, 0.5, 1e-6) && close(f, 0.5, 1e-6));
        let (_, _, fw) = precision_recall_f1(&yt, &yp, "weighted").unwrap();
        assert!(close(fw, 0.433_333, 1e-5));
        assert!(precision_recall_f1(&yt, &yp, "bogus").is_err());

        let a = t("[3, -0.5, 2, 7]");
        let b = t("[2.5, 0, 2, 8]");
        assert!(close(mse(&a, &b).unwrap(), 0.375, 1e-6));
        assert!(close(rmse(&a, &b).unwrap(), 0.375f32.sqrt(), 1e-6));
        assert!(close(mae(&a, &b).unwrap(), 0.5, 1e-6));
        assert!(close(r2_score(&a, &b).unwrap(), 0.948_608, 1e-5));

        let ll = log_loss(&t("[0, 1]"), &t("[[0.9, 0.1], [0.2, 0.8]]")).unwrap();
        assert!(close(ll, -(0.9f32.ln() + 0.8f32.ln()) / 2.0, 1e-6));
        let ll1 = log_loss(&t("[0, 1]"), &t("[0.1, 0.8]")).unwrap();
        assert!(close(ll1, ll, 1e-6));
    }

    #[test]
    fn roc_auc_uses_ranks_and_ties() {
        assert!(close(roc_auc(&t("[0, 0, 1, 1]"), &t("[0.1, 0.4, 0.35, 0.8]")).unwrap(), 0.75, 1e-6));
        assert!(close(roc_auc(&t("[0, 0, 1, 1]"), &t("[1, 1, 1, 1]")).unwrap(), 0.5, 1e-6));
        assert!(close(roc_auc(&t("[0, 1, 0, 1]"), &t("[0.1, 0.9, 0.2, 0.8]")).unwrap(), 1.0, 1e-6));
        assert!(roc_auc(&t("[1, 1]"), &t("[0.1, 0.2]")).is_err());
    }

    #[test]
    fn train_test_split_keeps_rows_paired() {
        rng::seed(11);
        let x = Tensor::arange(0.0, 20.0, 1.0).unwrap().reshape(&[10, 2]).unwrap();
        let y = Tensor::arange(0.0, 10.0, 1.0).unwrap();
        let (xtr, xte, ytr, yte) = train_test_split(&x, &y, 0.3, true).unwrap();
        assert_eq!((xtr.shape(), xte.shape()), (&[7, 2][..], &[3, 2][..]));
        assert_eq!((ytr.numel(), yte.numel()), (7, 3));
        for (xs, ys) in [(&xtr, &ytr), (&xte, &yte)] {
            for i in 0..ys.numel() {
                assert_eq!(xs.data()[i * 2], ys.data()[i] * 2.0);
            }
        }
        let (_, _, _, yte2) = train_test_split(&x, &y, 0.2, false).unwrap();
        assert_eq!(yte2.data(), &[8.0, 9.0]);
        assert!(train_test_split(&x, &y, 1.5, true).is_err());
    }

    #[test]
    fn cross_validation_scores_each_fold() {
        rng::seed(12);
        let (x, y) = blobs(&[[0.0, 0.0], [6.0, 6.0]], 40, 1.0);
        let scores =
            cross_val_score(|a, b| LogisticRegression::fit(a, b, 0.1, 200, 0.0).map(Model::LogisticRegression), &x, &y, 4).unwrap();
        assert_eq!(scores.len(), 4);
        assert!(scores.iter().all(|&s| s > 0.9), "{scores:?}");
        assert!(cross_val_score(|a, b| Knn::fit(a, b, 1, true).map(Model::Knn), &x, &y, 1).is_err());
    }
}
