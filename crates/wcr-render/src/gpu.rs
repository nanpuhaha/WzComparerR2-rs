//! wgpu 디바이스(헤드리스 포함).
//!
//! 골든 이미지 테스트는 창 없이 GPU에 그려 픽셀을 읽어야 한다(M3). 그래서 창·서피스와
//! 디바이스 생성을 분리한다. 서피스 연결은 `wcr-app`이 eframe을 통해 한다.
//!
//! # 주의
//!
//! * CI에는 GPU가 없다. `GpuContext::headless()`는 어댑터가 없으면 **오류 값을 돌려준다**(패닉 아님).
//!   GPU가 필요한 테스트는 이 오류를 "건너뜀"으로 처리해야 한다.
//! * wgpu 메이저는 eframe/egui-wgpu와 맞춘다(현재 30). 어긋나면 텍스처·디바이스를 공유할 수 없다.

use std::fmt;

/// GPU 초기화 오류.
#[derive(Debug)]
pub enum GpuError {
    /// 사용 가능한 어댑터가 없다(헤드리스 CI, 드라이버 없음).
    NoAdapter(String),
    /// 디바이스 요청 실패.
    Device(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter(msg) => write!(f, "어댑터 없음: {msg}"),
            Self::Device(msg) => write!(f, "디바이스 요청 실패: {msg}"),
        }
    }
}

impl std::error::Error for GpuError {}

/// wgpu 인스턴스·어댑터·디바이스 묶음.
#[derive(Debug)]
pub struct GpuContext {
    /// 인스턴스(서피스 생성에 필요).
    pub instance: wgpu::Instance,
    /// 선택된 어댑터.
    pub adapter: wgpu::Adapter,
    /// 논리 디바이스.
    pub device: wgpu::Device,
    /// 명령 큐.
    pub queue: wgpu::Queue,
}

impl GpuContext {
    /// 창 없이 기본 GPU 디바이스를 만든다.
    ///
    /// # Errors
    ///
    /// 어댑터를 못 찾거나 디바이스 요청이 거부되면 [`GpuError`]를 돌려준다.
    pub fn headless() -> Result<Self, GpuError> {
        let instance = wgpu::Instance::default();

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|err| GpuError::NoAdapter(err.to_string()))?;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("wcr-render"),
            ..Default::default()
        }))
        .map_err(|err| GpuError::Device(err.to_string()))?;

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }

    /// 어댑터 요약 문자열(로그·이슈 리포트용).
    #[must_use]
    pub fn adapter_summary(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} ({:?})", info.name, info.backend)
    }
}

#[cfg(test)]
mod tests {
    use super::GpuContext;

    /// GPU가 없는 환경(CI)에서는 그냥 통과한다. 있는 환경에서는 요약 문자열이 비어 있지 않아야 한다.
    #[test]
    fn headless_context_or_skip() {
        match GpuContext::headless() {
            Ok(ctx) => assert!(!ctx.adapter_summary().is_empty()),
            Err(err) => {
                // 어댑터가 없는 것은 실패가 아니다 — 이 테스트는 "패닉하지 않는다"만 보장한다.
                assert!(!err.to_string().is_empty());
            }
        }
    }
}
