//! 交错 PCM 到 16 kHz 单声道的转换。混音与插值共用一次输出分配。

use std::borrow::Cow;

use super::{AudioPcmChunk, MediaError, Pts};

impl AudioPcmChunk {
    /// 目标 AI 语音识别标准采样率（16kHz）。
    pub const ASR_TARGET_SAMPLE_RATE: u32 = 16_000;

    /// 借用交错 `f32` PCM 并转换为 16 kHz 单声道。
    ///
    /// # Errors
    ///
    /// 采样率或声道数为零，或样本数与声道数不对齐时，返回 [`MediaError::UnsupportedFormat`]。
    pub fn to_asr_pcm_16k_mono(&self) -> Result<Self, MediaError> {
        Self::convert_asr_pcm(
            self.pts,
            self.sample_rate,
            self.channels,
            Cow::Borrowed(&self.samples),
        )
    }

    /// 消耗交错 `f32` PCM 并转换为 16 kHz 单声道，目标格式的输入直接复用样本缓冲区。
    ///
    /// # Errors
    ///
    /// 采样率或声道数为零，或样本数与声道数不对齐时，返回 [`MediaError::UnsupportedFormat`]。
    pub fn into_asr_pcm_16k_mono(self) -> Result<Self, MediaError> {
        Self::convert_asr_pcm(
            self.pts,
            self.sample_rate,
            self.channels,
            Cow::Owned(self.samples),
        )
    }

    fn convert_asr_pcm(
        pts: Pts,
        sample_rate: u32,
        channels: u16,
        samples: Cow<'_, [f32]>,
    ) -> Result<Self, MediaError> {
        if sample_rate == 0 || channels == 0 {
            return Err(MediaError::UnsupportedFormat(
                "音频采样率与声道数必须大于 0".into(),
            ));
        }
        let width = usize::from(channels);
        if !samples.len().is_multiple_of(width) {
            return Err(MediaError::UnsupportedFormat(
                "交错 PCM 采样长度与声道数不对齐".into(),
            ));
        }

        let frames = samples.len() / width;
        let scale = 1.0 / f32::from(channels);
        let mix = |frame: &[f32]| frame.iter().copied().sum::<f32>() * scale;
        let mono = if frames == 0 {
            Vec::new()
        } else if sample_rate == Self::ASR_TARGET_SAMPLE_RATE {
            if width == 1 {
                samples.into_owned()
            } else {
                samples.chunks_exact(width).map(mix).collect()
            }
        } else if width == 1 {
            resample(frames, sample_rate, false, |idx| samples[idx])
        } else {
            resample(frames, sample_rate, true, |idx| {
                let start = idx * width;
                mix(&samples[start..start + width])
            })
        };
        Ok(Self {
            pts,
            sample_rate: Self::ASR_TARGET_SAMPLE_RATE,
            channels: 1,
            samples: mono,
        })
    }
}

fn interpolate(left: f32, right: f32, fraction: f32) -> f32 {
    left * (1.0 - fraction) + right * fraction
}

fn resample(
    frames: usize,
    sample_rate: u32,
    downmix: bool,
    sample: impl Fn(usize) -> f32,
) -> Vec<f32> {
    let target = AudioPcmChunk::ASR_TARGET_SAMPLE_RATE;
    let ratio = f64::from(sample_rate) / f64::from(target);
    let len = ((frames as f64) / ratio).round().max(1.0) as usize;
    let last = frames - 1;
    let mut output = Vec::with_capacity(len);
    if sample_rate.is_multiple_of(target) {
        let stride = (sample_rate / target) as usize;
        for idx in (0..frames).step_by(stride).take(len) {
            // 整数步长省去位置换算。保留右端点的零权重，维持有符号零和非有限值的语义。
            output.push(interpolate(sample(idx), sample((idx + 1).min(last)), 0.0));
        }
        return output;
    }

    // 单声道取值开销低，步长至少为 2 时相邻插值区间也不会复用源帧。
    let reuse = downmix && ratio < 2.0;
    let mut cached = None;
    for i in 0..len {
        let position = (i as f64) * ratio;
        let idx = (position.floor() as usize).min(last);
        let next = (idx + 1).min(last);
        let fraction = (position - idx as f64).clamp(0.0, 1.0) as f32;
        let (left, right) = match cached {
            Some((prev, left, right)) if idx == prev => (left, right),
            Some((prev, _, right)) if idx == prev + 1 => (right, sample(next)),
            _ => (sample(idx), sample(next)),
        };
        if reuse {
            cached = Some((idx, left, right));
        }
        output.push(interpolate(left, right, fraction));
    }
    output
}
