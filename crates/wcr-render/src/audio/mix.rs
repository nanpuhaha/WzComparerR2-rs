//! 채널·샘플레이트 변환: 디코드한 PCM을 **장치가 요구하는 포맷**으로 맞춘다 (MAP-11).
//!
//! # 왜 필요한가
//!
//! WZ 사운드는 8kHz 모노(효과음)부터 44.1kHz 스테레오(BGM)까지 제각각인데, 출력 장치는
//! 보통 44.1/48kHz 스테레오(또는 모노)로 고정이다. 맞추지 않고 그대로 밀어 넣으면
//! 8kHz 효과음이 5~6배 빠르게 지나가고, 모노가 스테레오 버퍼의 절반만 채워져 잡음이 섞인다.
//!
//! # 방법
//!
//! * 샘플레이트가 다르면 **선형 보간**으로 리샘플한다. 프레임 시간 간격을 비율만큼 늘리므로
//!   길이와 피치가 원본과 같아진다(속도가 아니라 피치가 유지된다).
//! * 채널은 같으면 그대로, 모노→N은 복제, N→모노는 평균, 그 밖은 소스 채널을 돌려 채운다.
//!
//! 선형 보간은 BGM에도 충분하고(들리는 차이는 고주파의 미세한 감쇠) 계산이 콜백 밖에서 한 번뿐이라
//! 비용이 문제되지 않는다. 더 좋은 필터가 필요해지면 이 함수 하나만 바꾸면 된다.

use super::{MAX_AUDIO_CHANNELS, MAX_AUDIO_SAMPLES, PcmAudio};

/// 원본 PCM을 장치의 샘플레이트·채널 수에 맞춘 **인터리브 f32**로 바꾼다.
///
/// 반환값은 `프레임 × channels` 길이의 인터리브 샘플이다. 샘플레이트나 채널이 0이거나
/// 입력이 비어 있거나 출력이 상한([`MAX_AUDIO_SAMPLES`])을 넘으면 빈 벡터를 돌려준다(패닉 없음).
#[must_use]
pub fn to_device_format(source: &PcmAudio, sample_rate: u32, channels: u16) -> Vec<f32> {
    if source.channels == 0
        || channels == 0
        || source.channels > MAX_AUDIO_CHANNELS
        || channels > MAX_AUDIO_CHANNELS
        || source.sample_rate == 0
        || sample_rate == 0
        || source.sample_rate > super::MAX_AUDIO_SAMPLE_RATE
        || sample_rate > super::MAX_AUDIO_SAMPLE_RATE
    {
        return Vec::new();
    }
    let src_channels = usize::from(source.channels);
    let dst_channels = usize::from(channels);
    let src_frames = source.samples.len() / src_channels;
    if src_frames == 0 {
        return Vec::new();
    }

    let ratio = f64::from(source.sample_rate) / f64::from(sample_rate);
    let same_rate = (ratio - 1.0).abs() < f64::EPSILON;
    // 출력 길이 = 원본 길이 / 비율. 반올림해 10ms가 8kHz 80프레임 ↔ 48kHz 480프레임으로 간다.
    let dst_frames = if same_rate {
        src_frames
    } else {
        let estimated = (src_frames as f64 / ratio).round().max(1.0);
        if !estimated.is_finite() || estimated > MAX_AUDIO_SAMPLES as f64 {
            return Vec::new();
        }
        estimated as usize
    };
    let Some(dst_samples) = dst_frames.checked_mul(dst_channels) else {
        return Vec::new();
    };
    if dst_samples > MAX_AUDIO_SAMPLES {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(dst_samples);
    for index in 0..dst_frames {
        if same_rate {
            let start = index * src_channels;
            let frame = &source.samples[start..start + src_channels];
            for channel in 0..dst_channels {
                out.push(sanitize_sample(pick(
                    frame,
                    src_channels,
                    dst_channels,
                    channel,
                )));
            }
            continue;
        }

        let position = index as f64 * ratio;
        let base = position.floor();
        let fraction = (position - base) as f32;
        let first = (base as usize).min(src_frames - 1);
        let second = (first + 1).min(src_frames - 1);
        let frame_a = &source.samples[first * src_channels..(first + 1) * src_channels];
        let frame_b = &source.samples[second * src_channels..(second + 1) * src_channels];
        for channel in 0..dst_channels {
            let a = sanitize_sample(pick(frame_a, src_channels, dst_channels, channel));
            let b = sanitize_sample(pick(frame_b, src_channels, dst_channels, channel));
            out.push(sanitize_sample(a + (b - a) * fraction));
        }
    }
    out
}

fn sanitize_sample(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// 한 프레임에서 출력 채널 `channel`의 값을 고른다.
fn pick(frame: &[f32], src_channels: usize, dst_channels: usize, channel: usize) -> f32 {
    if src_channels == dst_channels {
        frame[channel]
    } else if dst_channels == 1 {
        // 다운믹스: 모든 채널의 평균(위상 반전이 없으면 클리핑이 줄어든다).
        frame.iter().sum::<f32>() / src_channels as f32
    } else if src_channels == 1 {
        // 업믹스: 모노를 모든 채널에 복제.
        frame[0]
    } else {
        // 2→5.1 같은 경우: 소스 채널을 돌려 채운다(L,R,L,R,…). WZ 사운드는 모노/스테레오뿐이다.
        frame[channel % src_channels]
    }
}

#[cfg(test)]
mod tests {
    use super::to_device_format;
    use crate::audio::PcmAudio;

    fn mono(sample_rate: u32, samples: Vec<f32>) -> PcmAudio {
        PcmAudio {
            sample_rate,
            channels: 1,
            samples,
        }
    }

    fn stereo(sample_rate: u32, frames: &[[f32; 2]]) -> PcmAudio {
        let mut samples = Vec::with_capacity(frames.len() * 2);
        for frame in frames {
            samples.extend_from_slice(frame);
        }
        PcmAudio {
            sample_rate,
            channels: 2,
            samples,
        }
    }

    #[test]
    fn same_format_is_passed_through_unchanged() {
        let source = stereo(44_100, &[[0.25, -0.25], [0.5, -0.5]]);
        let out = to_device_format(&source, 44_100, 2);
        assert_eq!(out, vec![0.25, -0.25, 0.5, -0.5]);
    }

    #[test]
    fn mono_is_duplicated_to_every_output_channel() {
        let source = mono(8_000, vec![0.1, 0.2]);
        assert_eq!(
            to_device_format(&source, 8_000, 2),
            vec![0.1, 0.1, 0.2, 0.2]
        );
    }

    #[test]
    fn stereo_is_averaged_to_mono() {
        let source = stereo(8_000, &[[1.0, 0.0], [0.5, -0.5]]);
        assert_eq!(to_device_format(&source, 8_000, 1), vec![0.5, 0.0]);
    }

    #[test]
    fn resampling_keeps_duration() {
        // 8kHz 80프레임(10ms) → 48kHz: 480프레임(10ms)이어야 한다.
        let source = mono(8_000, vec![0.0; 80]);
        let out = to_device_format(&source, 48_000, 1);
        assert_eq!(out.len(), 480);

        // 44.1kHz 441프레임(10ms) → 48kHz: 480프레임.
        let source = mono(44_100, vec![0.0; 441]);
        assert_eq!(to_device_format(&source, 48_000, 1).len(), 480);

        // 다운샘플도 같은 길이를 유지한다.
        let source = mono(48_000, vec![0.0; 480]);
        assert_eq!(to_device_format(&source, 8_000, 1).len(), 80);
    }

    #[test]
    fn resampled_sine_keeps_its_frequency() {
        // 1kHz 사인파를 8kHz에서 만들어 44.1kHz로 올린 뒤, 영교차 횟수로 주파수를 확인한다.
        let source_rate = 8_000_u32;
        let source: Vec<f32> = (0..800)
            .map(|index| {
                let t = index as f32 / source_rate as f32;
                (std::f32::consts::TAU * 1_000.0 * t).sin()
            })
            .collect();
        let out = to_device_format(&mono(source_rate, source), 44_100, 1);
        // 100ms 동안 1kHz는 영교차가 약 200번(음→양 100번).
        let crossings = out
            .windows(2)
            .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
            .count();
        assert!(
            (95..=105).contains(&crossings),
            "1kHz가 유지되어야 한다(영교차 {crossings}회)"
        );
    }

    #[test]
    fn peak_is_preserved_through_resampling() {
        let source = mono(8_000, vec![1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0]);
        let out = to_device_format(&source, 44_100, 1);
        assert!(out.iter().all(|value| value.abs() <= 1.0));
        assert!(out.iter().any(|value| *value > 0.9));
    }

    #[test]
    fn empty_or_zero_rate_input_returns_empty() {
        assert!(to_device_format(&mono(8_000, Vec::new()), 48_000, 2).is_empty());
        assert!(to_device_format(&mono(0, vec![0.0, 1.0]), 48_000, 2).is_empty());
        assert!(to_device_format(&mono(8_000, vec![0.0, 1.0]), 0, 2).is_empty());
    }

    #[test]
    fn stereo_upmix_to_six_channels_repeats_source_channels() {
        let source = stereo(48_000, &[[0.5, -0.5]]);
        let out = to_device_format(&source, 48_000, 6);
        assert_eq!(out, vec![0.5, -0.5, 0.5, -0.5, 0.5, -0.5]);
    }

    #[test]
    fn zero_channels_returns_empty() {
        assert!(to_device_format(&mono(48_000, vec![0.1, 0.2]), 48_000, 0).is_empty());
        let zero_src = PcmAudio {
            sample_rate: 48_000,
            channels: 0,
            samples: vec![0.1, 0.2],
        };
        assert!(to_device_format(&zero_src, 48_000, 2).is_empty());
    }

    #[test]
    fn extreme_sample_rate_amplification_is_rejected_without_oom() {
        // 50,000프레임 @ 1Hz → 48kHz 스테레오 = 4.8e9 샘플(19.2GB OOM 시도) → 상한 초과로 빈 벡터 반환.
        let source = mono(1, vec![0.0; 50_000]);
        assert!(to_device_format(&source, 48_000, 2).is_empty());
    }

    #[test]
    fn nan_samples_are_sanitized_to_zero() {
        let source = mono(8_000, vec![f32::NAN, 0.5]);
        let out = to_device_format(&source, 16_000, 1);
        assert!(out.iter().all(|sample| sample.is_finite()));
    }
}
