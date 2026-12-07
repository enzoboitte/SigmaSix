//! Port of `src/core/ConfigFile.hpp`: loads a (possibly encrypted) `.yml`
//! file into a [`SigmaConfig`]. Defaults are used when the file or a key is missing.

use std::ffi::CString;

use sigma_yaml::Node;

#[derive(Debug, Clone, PartialEq)]
pub struct SigmaConfigDebug
{
    pub show_fps: bool,
    pub log_lvl:  i32,
}

impl Default for SigmaConfigDebug
{
    fn default() -> Self
    {
        Self
        {
            show_fps: false,
            log_lvl:  7,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SigmaConfigWindow
{
    pub width:  i32,
    pub height: i32,
    pub title:  String,
    pub fps:    i32,
}

impl Default for SigmaConfigWindow
{
    fn default() -> Self
    {
        Self
        {
            width:  800,
            height: 600,
            title:  "Sigmasix".to_string(),
            fps:    60,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SigmaConfigAudio
{
    /// 0..100
    pub volume: i32,
}

impl Default for SigmaConfigAudio
{
    fn default() -> Self
    { Self { volume: 80 } }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SigmaConfig
{
    pub debug:  SigmaConfigDebug,
    pub window: SigmaConfigWindow,
    pub audio:  SigmaConfigAudio,
}

#[derive(Debug, Clone)]
pub struct ConfigFile
{
    pub data:  SigmaConfig,
    pub ok:    bool,
    pub error: String,
}

impl ConfigFile
{
    pub fn new(path: &str) -> Self
    {
        let (doc, ok, error) = match sigma_yaml::load_file(path)
        {
            Ok(doc) => (doc, true, String::new()),
            Err(e) =>
            {
                if let Ok(msg) = CString::new(format!("Config: {e}"))
                {
                    unsafe {
                        raylib::ffi::TraceLog(
                            raylib::ffi::TraceLogLevel::LOG_WARNING as i32,
                            c"%s".as_ptr(),
                            msg.as_ptr(),
                        );
                    }
                }
                (Node::default(), false, e)
            }
        };
        Self
        {
            data: Self::from_node(&doc),
            ok,
            error,
        }
    }

    fn from_node(doc: &Node) -> SigmaConfig
    {
        let mut data = SigmaConfig::default();

        let w              = &doc["Window"];
        data.window.width  = w["Width"].as_int_or(data.window.width as i64) as i32;
        data.window.height = w["Height"].as_int_or(data.window.height as i64) as i32;
        data.window.title  = w["Title"].as_string_or(&data.window.title);
        data.window.fps    = w["Fps"].as_int_or(data.window.fps as i64) as i32;

        let d               = &doc["Debug"];
        data.debug.show_fps = d["ShowFps"].as_bool_or(data.debug.show_fps);
        data.debug.log_lvl  = d["LogLvl"].as_int_or(data.debug.log_lvl as i64) as i32;

        let a             = &doc["Audio"];
        data.audio.volume = a["Volume"].as_int_or(data.audio.volume as i64) as i32;

        data
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn loads_assets_config()
    {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/config.yml");
        let cfg  = ConfigFile::new(path);
        assert!(cfg.ok, "{}", cfg.error);
        assert_eq!(cfg.data.window.width, 800);
        assert_eq!(cfg.data.window.height, 600);
        assert_eq!(cfg.data.window.title, "Sigmasix");
        assert_eq!(cfg.data.window.fps, 60);
        assert!(cfg.data.debug.show_fps);
        assert_eq!(cfg.data.debug.log_lvl, 0);
        assert_eq!(cfg.data.audio.volume, 80);
    }

    #[test]
    fn missing_file_uses_defaults()
    {
        let cfg = ConfigFile::new("/nonexistent/sigmasix/config.yml");
        assert!(!cfg.ok);
        assert!(!cfg.error.is_empty());
        assert_eq!(cfg.data, SigmaConfig::default());
    }
}
