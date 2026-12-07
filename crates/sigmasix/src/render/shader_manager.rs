use raylib::ffi;
use std::collections::HashMap;
use std::ffi::{c_void, CString};
use std::ptr;

/// Caches raylib shaders by name and unloads them on drop.
#[derive(Default)]
pub struct ShaderManager
{
    shaders: HashMap<String, ffi::Shader>,
}

impl ShaderManager
{
    pub fn new() -> Self
    {
        Self::default()
    }

    /// Loads a shader (vertex and/or fragment path; `None` uses raylib's default)
    /// or returns the cached one if `name` was already loaded.
    pub fn load(&mut self, name: &str, vs: Option<&str>, fs: Option<&str>) -> &mut ffi::Shader
    {
        self.shaders.entry(name.to_string()).or_insert_with(|| {
            let vs_c = vs.map(|s| CString::new(s).expect("shader path contains NUL"));
            let fs_c = fs.map(|s| CString::new(s).expect("shader path contains NUL"));
            unsafe {
                ffi::LoadShader(
                    vs_c.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
                    fs_c.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
                )
            }
        })
    }

    /// Panics if the shader was not loaded (same as `std::unordered_map::at`).
    pub fn get(&mut self, name: &str) -> &mut ffi::Shader
    {
        self.shaders
            .get_mut(name)
            .unwrap_or_else(|| panic!("shader '{name}' not loaded"))
    }

    /// Ratio between the real framebuffer size and raylib's screen size.
    /// On macOS Retina, GLFW 3.4 scales the framebuffer (x2) even without
    /// FLAG_WINDOW_HIGHDPI, so `gl_FragCoord` is not in screen units.
    pub fn pixel_scale() -> f32
    {
        extern "C" {
            fn glfwGetCurrentContext() -> *mut c_void;
            fn glfwGetFramebufferSize(window: *mut c_void, width: *mut i32, height: *mut i32);
        }
        let (mut fb_w, mut fb_h) = (0i32, 0i32);
        let screen_w = unsafe {
            // GetWindowHandle() returns an NSWindow* on macOS, not a GLFWwindow*.
            let window = glfwGetCurrentContext();
            if !window.is_null()
            {
                glfwGetFramebufferSize(window, &mut fb_w, &mut fb_h);
            }
            ffi::GetScreenWidth()
        };
        if fb_w > 0 && screen_w > 0
        {
            fb_w as f32 / screen_w as f32
        }
        else
        {
            1.0
        }
    }

    /// Sets `uPixelScale` so screen-space shaders can convert `gl_FragCoord`.
    pub fn set_pixel_scale(shader: &ffi::Shader)
    {
        Self::set_float(
            shader,
            Self::location(shader, "uPixelScale"),
            Self::pixel_scale(),
        );
    }

    pub fn location(shader: &ffi::Shader, uniform: &str) -> i32
    {
        let c = CString::new(uniform).expect("uniform name contains NUL");
        unsafe { ffi::GetShaderLocation(*shader, c.as_ptr()) }
    }

    pub fn set_float(shader: &ffi::Shader, loc: i32, v: f32)
    {
        unsafe {
            ffi::SetShaderValue(
                *shader,
                loc,
                &v as *const f32 as *const c_void,
                ffi::ShaderUniformDataType::SHADER_UNIFORM_FLOAT as i32,
            )
        }
    }

    pub fn set_int(shader: &ffi::Shader, loc: i32, v: i32)
    {
        unsafe {
            ffi::SetShaderValue(
                *shader,
                loc,
                &v as *const i32 as *const c_void,
                ffi::ShaderUniformDataType::SHADER_UNIFORM_INT as i32,
            )
        }
    }

    pub fn set_vec2(shader: &ffi::Shader, loc: i32, v: [f32; 2])
    {
        unsafe {
            ffi::SetShaderValue(
                *shader,
                loc,
                v.as_ptr() as *const c_void,
                ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC2 as i32,
            )
        }
    }

    pub fn set_vec3(shader: &ffi::Shader, loc: i32, v: [f32; 3])
    {
        unsafe {
            ffi::SetShaderValue(
                *shader,
                loc,
                v.as_ptr() as *const c_void,
                ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC3 as i32,
            )
        }
    }

    pub fn set_vec4(shader: &ffi::Shader, loc: i32, v: [f32; 4])
    {
        unsafe {
            ffi::SetShaderValue(
                *shader,
                loc,
                v.as_ptr() as *const c_void,
                ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC4 as i32,
            )
        }
    }
}

impl Drop for ShaderManager
{
    fn drop(&mut self)
    {
        for (_, s) in self.shaders.drain()
        {
            unsafe { ffi::UnloadShader(s) };
        }
    }
}
