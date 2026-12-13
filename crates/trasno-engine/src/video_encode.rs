//! Códecs e codificadores de vídeo para comprimir: H.264, H.265 e AV1, co procesador ou coa GPU
//! (NVIDIA NVENC, Intel Quick Sync, AMD AMF). A calidade exprésase sempre na escala de CRF de x264
//! (a que ve o usuario) e aquí tradúcese ao valor equivalente de cada códec e codificador.

use crate::ffmpeg;
use serde::Serialize;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    H264,
    H265,
    Av1,
}

impl Codec {
    /// Calquera valor descoñecido ou baleiro é H.264, o que abre en todas partes.
    pub fn parse(s: &str) -> Codec {
        match s {
            "h265" | "hevc" => Codec::H265,
            "av1" => Codec::Av1,
            _ => Codec::H264,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Codec::H264 => "h264",
            Codec::H265 => "h265",
            Codec::Av1 => "av1",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hw {
    Cpu,
    Nvenc,
    Qsv,
    Amf,
}

impl Hw {
    /// Calquera valor descoñecido ou baleiro é o procesador, que sempre está e dá a mellor calidade por peso.
    pub fn parse(s: &str) -> Hw {
        match s {
            "nvenc" => Hw::Nvenc,
            "qsv" => Hw::Qsv,
            "amf" => Hw::Amf,
            _ => Hw::Cpu,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Hw::Cpu => "cpu",
            Hw::Nvenc => "nvenc",
            Hw::Qsv => "qsv",
            Hw::Amf => "amf",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Fast,
    Medium,
    Slow,
}

impl Speed {
    /// `preset` baleiro: o que pida o perfil (con «compat», lento; se non, equilibrado).
    pub fn of(preset: &str, compat: bool) -> Speed {
        match preset {
            "fast" => Speed::Fast,
            "slow" => Speed::Slow,
            "medium" => Speed::Medium,
            _ if compat => Speed::Slow,
            _ => Speed::Medium,
        }
    }
}

pub fn encoder(c: Codec, h: Hw) -> &'static str {
    match (c, h) {
        (Codec::H264, Hw::Cpu) => "libx264",
        (Codec::H265, Hw::Cpu) => "libx265",
        (Codec::Av1, Hw::Cpu) => "libsvtav1",
        (Codec::H264, Hw::Nvenc) => "h264_nvenc",
        (Codec::H265, Hw::Nvenc) => "hevc_nvenc",
        (Codec::Av1, Hw::Nvenc) => "av1_nvenc",
        (Codec::H264, Hw::Qsv) => "h264_qsv",
        (Codec::H265, Hw::Qsv) => "hevc_qsv",
        (Codec::Av1, Hw::Qsv) => "av1_qsv",
        (Codec::H264, Hw::Amf) => "h264_amf",
        (Codec::H265, Hw::Amf) => "hevc_amf",
        (Codec::Av1, Hw::Amf) => "av1_amf",
    }
}

/// Só o procesador, con H.264 ou H.265, sabe facer dúas pasadas.
pub fn two_pass_ok(c: Codec, h: Hw) -> bool {
    h == Hw::Cpu && matches!(c, Codec::H264 | Codec::H265)
}

/// O CRF da escala de x264 convertido ao valor do códec: H.265 e AV1 dan a mesma calidade cun número máis alto.
pub fn quality_value(c: Codec, h: Hw, crf: u8) -> u32 {
    let base = u32::from(crf);
    match (c, h) {
        (Codec::H264, Hw::Cpu) => base.clamp(16, 45),
        (Codec::H265, Hw::Cpu) => (base + 5).clamp(18, 51),
        (Codec::Av1, Hw::Cpu) => (base + 10).clamp(20, 63),
        (Codec::H264, _) => base.clamp(10, 51),
        (Codec::H265, _) => (base + 5).clamp(10, 51),
        (Codec::Av1, _) => (base + 10).clamp(10, 51),
    }
}

pub struct Params<'a> {
    pub codec: Codec,
    pub hw: Hw,
    pub speed: Speed,
    /// Perfil High 4.1 en H.264 (o que abre en case todo).
    pub compat: bool,
    /// Calidade constante (escala de x264). Ignórase se hai `kbps`.
    pub crf: Option<u8>,
    /// Bitrate fixo da imaxe en kbps.
    pub kbps: Option<u32>,
    pub vf: &'a Option<String>,
}

/// Argumentos de ffmpeg para o vídeo: codificador, velocidade, calidade ou bitrate, formato de píxel e filtros.
pub fn args(p: &Params) -> Vec<String> {
    let s = |x: &str| x.to_string();
    let mut a: Vec<String> = vec![s("-c:v"), s(encoder(p.codec, p.hw))];
    // Velocidade.
    let (pk, pv) = match (p.hw, p.codec) {
        (Hw::Cpu, Codec::Av1) => ("-preset", match p.speed { Speed::Fast => "10", Speed::Medium => "7", Speed::Slow => "5" }),
        (Hw::Cpu, _) => ("-preset", match p.speed { Speed::Fast => "fast", Speed::Medium => "medium", Speed::Slow => "slow" }),
        (Hw::Nvenc, _) => ("-preset", match p.speed { Speed::Fast => "p2", Speed::Medium => "p4", Speed::Slow => "p6" }),
        (Hw::Qsv, _) => ("-preset", match p.speed { Speed::Fast => "faster", Speed::Medium => "medium", Speed::Slow => "slower" }),
        (Hw::Amf, _) => ("-quality", match p.speed { Speed::Fast => "speed", Speed::Medium => "balanced", Speed::Slow => "quality" }),
    };
    a.extend([s(pk), s(pv)]);
    a.extend([s("-pix_fmt"), s(if p.hw == Hw::Qsv { "nv12" } else { "yuv420p" })]);
    // Calidade ou bitrate.
    if let Some(k) = p.kbps {
        if p.hw == Hw::Amf {
            a.extend([s("-rc"), s("vbr_peak")]);
        }
        a.extend([s("-b:v"), format!("{k}k")]);
    } else if let Some(c) = p.crf {
        let q = quality_value(p.codec, p.hw, c).to_string();
        match p.hw {
            Hw::Cpu => a.extend([s("-crf"), q]),
            Hw::Nvenc => a.extend([s("-rc"), s("vbr"), s("-cq"), q, s("-b:v"), s("0")]),
            Hw::Qsv => a.extend([s("-global_quality"), q]),
            Hw::Amf => a.extend([s("-rc"), s("cqp"), s("-qp_i"), q.clone(), s("-qp_p"), q]),
        }
    }
    // Axustes propios do códec.
    match p.codec {
        Codec::H264 if p.compat => {
            a.extend([s("-profile:v"), s("high")]);
            if matches!(p.hw, Hw::Cpu | Hw::Nvenc) {
                a.extend([s("-level"), s("4.1")]);
            }
        }
        // As Apple só abren HEVC en MP4 coa etiqueta hvc1.
        Codec::H265 => {
            a.extend([s("-tag:v"), s("hvc1")]);
            if p.hw == Hw::Cpu {
                a.extend([s("-x265-params"), s("log-level=error")]);
            }
        }
        _ => {}
    }
    if let Some(f) = p.vf {
        a.extend([s("-vf"), f.clone()]);
    }
    a
}

/// Un codificador que funciona neste equipo.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EncoderInfo {
    pub codec: String,
    /// «cpu», «nvenc», «qsv» ou «amf».
    pub encoder: String,
}

fn null_sink() -> &'static str {
    if cfg!(windows) { "NUL" } else { "/dev/null" }
}

/// Proba de verdade: codifica uns fotogramas negros. Que ffmpeg liste un codificador non quere dicir que haxa a GPU.
fn works(c: Codec, h: Hw) -> bool {
    let Ok(bin) = ffmpeg::ffmpeg_path() else { return false };
    let none = None;
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=320x240:r=25:d=0.4", "-frames:v", "6"].iter().map(|x| x.to_string()).collect();
    a.extend(args(&Params { codec: c, hw: h, speed: Speed::Fast, compat: false, crf: Some(30), kbps: None, vf: &none }));
    a.extend(["-an", "-f", "null", null_sink()].iter().map(|x| x.to_string()));
    let mut cmd = Command::new(bin);
    cmd.args(&a).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    ffmpeg::hide_console(&mut cmd);
    let Ok(mut child) = cmd.spawn() else { return false };
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return st.success(),
            Ok(None) if t0.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(40)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

static CACHE: Mutex<Option<(String, Vec<EncoderInfo>)>> = Mutex::new(None);

/// Os codificadores que funcionan no equipo (procesador e GPU), probados en paralelo e lembrados mentres non cambie o ffmpeg.
pub fn available() -> Vec<EncoderInfo> {
    let Ok(bin) = ffmpeg::ffmpeg_path() else { return Vec::new() };
    let key = bin.to_string_lossy().to_string();
    if let Some((k, v)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if *k == key {
            return v.clone();
        }
    }
    let combos: Vec<(Codec, Hw)> = [Codec::H264, Codec::H265, Codec::Av1].iter().flat_map(|c| [Hw::Cpu, Hw::Nvenc, Hw::Qsv, Hw::Amf].map(|h| (*c, h))).collect();
    let ok: Vec<bool> = std::thread::scope(|sc| {
        let hs: Vec<_> = combos.iter().map(|(c, h)| sc.spawn(move || works(*c, *h))).collect();
        hs.into_iter().map(|h| h.join().unwrap_or(false)).collect()
    });
    let list: Vec<EncoderInfo> = combos.iter().zip(ok).filter(|(_, ok)| *ok).map(|((c, h), _)| EncoderInfo { codec: c.id().into(), encoder: h.id().into() }).collect();
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, list.clone()));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valores_descoñecidos_son_h264_e_procesador() {
        assert_eq!(Codec::parse(""), Codec::H264);
        assert_eq!(Codec::parse("xyz"), Codec::H264);
        assert_eq!(Codec::parse("hevc"), Codec::H265);
        assert_eq!(Hw::parse(""), Hw::Cpu);
        assert_eq!(Hw::parse("raro"), Hw::Cpu);
    }

    #[test]
    fn a_calidade_equivale_entre_codecs() {
        assert_eq!(quality_value(Codec::H264, Hw::Cpu, 23), 23);
        assert!(quality_value(Codec::H265, Hw::Cpu, 23) > 23);
        assert!(quality_value(Codec::Av1, Hw::Cpu, 23) > quality_value(Codec::H265, Hw::Cpu, 23));
        assert_eq!(quality_value(Codec::Av1, Hw::Nvenc, 45), 51);
    }

    #[test]
    fn velocidade_do_perfil() {
        assert_eq!(Speed::of("", true), Speed::Slow);
        assert_eq!(Speed::of("", false), Speed::Medium);
        assert_eq!(Speed::of("fast", true), Speed::Fast);
    }

    #[test]
    fn so_o_procesador_fai_dous_pasos() {
        assert!(two_pass_ok(Codec::H264, Hw::Cpu));
        assert!(two_pass_ok(Codec::H265, Hw::Cpu));
        assert!(!two_pass_ok(Codec::Av1, Hw::Cpu));
        assert!(!two_pass_ok(Codec::H264, Hw::Nvenc));
    }

    #[test]
    fn argumentos_por_codificador() {
        let none = None;
        let p = |codec, hw, crf, kbps| args(&Params { codec, hw, speed: Speed::Medium, compat: true, crf, kbps, vf: &none }).join(" ");
        let x264 = p(Codec::H264, Hw::Cpu, Some(20), None);
        assert!(x264.contains("libx264") && x264.contains("-crf 20") && x264.contains("-profile:v high"));
        let x265 = p(Codec::H265, Hw::Cpu, Some(20), None);
        assert!(x265.contains("libx265") && x265.contains("-crf 25") && x265.contains("hvc1"));
        let nv = p(Codec::H265, Hw::Nvenc, Some(20), None);
        assert!(nv.contains("hevc_nvenc") && nv.contains("-cq 25") && nv.contains("-b:v 0"));
        let amf = p(Codec::H264, Hw::Amf, None, Some(3000));
        assert!(amf.contains("h264_amf") && amf.contains("-b:v 3000k") && !amf.contains("-level"));
        let svt = p(Codec::Av1, Hw::Cpu, Some(28), None);
        assert!(svt.contains("libsvtav1") && svt.contains("-crf 38") && !svt.contains("-profile:v"));
    }

    #[test]
    fn filtros_entran_en_vf() {
        let vf = Some("yadif".to_string());
        let a = args(&Params { codec: Codec::H264, hw: Hw::Cpu, speed: Speed::Medium, compat: false, crf: Some(23), kbps: None, vf: &vf });
        assert!(a.windows(2).any(|w| w[0] == "-vf" && w[1] == "yadif"));
    }
}
