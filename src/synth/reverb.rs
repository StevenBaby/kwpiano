/// Small Freeverb-style stereo reverb (8 damped combs + 4 allpasses per side,
/// right side detuned by a few samples for stereo width).
struct RevComb {
    buf: Vec<f32>,
    idx: usize,
    store: f32,
    damp: f32,
    feedback: f32,
}

impl RevComb {
    fn new(len: usize, damp: f32, feedback: f32) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
            store: 0.0,
            damp,
            feedback,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let out = self.buf[self.idx];
        self.store = out * (1.0 - self.damp) + self.store * self.damp;
        self.buf[self.idx] = x + self.store * self.feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }

    pub(crate) fn clear(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
        self.store = 0.0;
    }
}

struct RevAllPass {
    buf: Vec<f32>,
    idx: usize,
}

impl RevAllPass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let bufout = self.buf[self.idx];
        self.buf[self.idx] = x + bufout * 0.5;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        bufout - x
    }

    pub(crate) fn clear(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
    }
}

pub(crate) struct Reverb {
    combs_l: Vec<RevComb>,
    combs_r: Vec<RevComb>,
    aps_l: Vec<RevAllPass>,
    aps_r: Vec<RevAllPass>,
    pub(crate) wet_cur: f32,
    pub(crate) wet_target: f32,
}

impl Reverb {
    const COMB_TUNING: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
    const ALLPASS_TUNING: [usize; 4] = [556, 441, 341, 225];
    const STEREO_SPREAD: usize = 23;

    pub(crate) fn new(sr: f32, wet: f32) -> Self {
        let scale = (sr / 44_100.0).max(0.25);
        let sc = |n: usize| ((n as f32) * scale).round().max(1.0) as usize;
        let damp = 0.28;
        let feedback = 0.86;
        let combs_l = Self::COMB_TUNING
            .iter()
            .map(|&n| RevComb::new(sc(n), damp, feedback))
            .collect();
        let combs_r = Self::COMB_TUNING
            .iter()
            .map(|&n| RevComb::new(sc(n + Self::STEREO_SPREAD), damp, feedback))
            .collect();
        let aps_l = Self::ALLPASS_TUNING
            .iter()
            .map(|&n| RevAllPass::new(sc(n)))
            .collect();
        let aps_r = Self::ALLPASS_TUNING
            .iter()
            .map(|&n| RevAllPass::new(sc(n + Self::STEREO_SPREAD)))
            .collect();
        Self {
            combs_l,
            combs_r,
            aps_l,
            aps_r,
            wet_cur: wet,
            wet_target: wet,
        }
    }

    pub(crate) fn clear(&mut self) {
        for c in self.combs_l.iter_mut().chain(self.combs_r.iter_mut()) {
            c.clear();
        }
        for a in self.aps_l.iter_mut().chain(self.aps_r.iter_mut()) {
            a.clear();
        }
        self.wet_cur = self.wet_target;
    }

    /// Add the wet signal into the stereo interleaved buffer `out`.
    pub(crate) fn process(&mut self, out: &mut [f32], frames: usize) {
        self.wet_cur += (self.wet_target - self.wet_cur) * 0.08;
        let wet = self.wet_cur;
        let active = wet > 1.0e-4 || self.wet_target > 1.0e-4;
        if !active {
            // Still flush buffers so a later enable starts clean.
            if self.combs_l[0].store != 0.0 {
                for c in self.combs_l.iter_mut().chain(self.combs_r.iter_mut()) {
                    c.store = 0.0;
                }
            }
            return;
        }
        for i in 0..frames {
            let l = out[2 * i];
            let r = out[2 * i + 1];
            let x = (l + r) * 0.5 * 0.015;
            let mut wl = 0.0f32;
            for c in self.combs_l.iter_mut() {
                wl += c.process(x);
            }
            let mut wr = 0.0f32;
            for c in self.combs_r.iter_mut() {
                wr += c.process(x);
            }
            for a in self.aps_l.iter_mut() {
                wl = a.process(wl);
            }
            for a in self.aps_r.iter_mut() {
                wr = a.process(wr);
            }
            out[2 * i] = l + wl * wet;
            out[2 * i + 1] = r + wr * wet;
        }
    }
}
