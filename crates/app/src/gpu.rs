//! Власний шейдер: egui painter на 100 тис. відрізків дає 14 кадрів/с, відеопам'ять — у рази більше.
use crate::scene::Mesh;
use eframe::egui::Color32;
use eframe::glow::{self, HasContext};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Lines,
    /// Лінія ~3 точки завтовшки: glLineWidth > 1 є не всюди, тому малюємо кілька разів зі зсувом.
    Thick,
    /// Кружечки в точках.
    Dots(f32),
}

/// Одна сітка на екрані. Номер у списку — її буфер у відеопам'яті.
pub struct Batch {
    pub mesh: Arc<Mesh>,
    /// Масштаб і зсув для шейдера.
    pub place: [f32; 4],
    /// Поворот і розтяг точок сітки перед цим — для показу під час перетягування.
    pub turn: [f32; 4],
    pub draws: Vec<(Color32, (i32, i32))>,
    pub look: Look,
}

/// Мова шейдерів відеокарти. Стара (OpenGL 2.1 і 3.0, OpenGL ES 2) не знає `in` і `out`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Glsl {
    Gl120,
    Gl140,
    Es100,
    Es300,
}

impl Glsl {
    /// За рядком відеокарти: «4.60 NVIDIA», «1.20», «OpenGL ES GLSL ES 3.00». Незрозумілий рядок — найстаріша мова: її знають усі.
    fn of(version: &str) -> Glsl {
        let start = version.find(|c: char| c.is_ascii_digit()).unwrap_or(version.len());
        let mut numbers = version[start..].split(|c: char| !c.is_ascii_digit()).map(|n| n.parse::<u32>().unwrap_or(0));
        let (major, minor) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
        match (version[..start].contains(" ES "), major, minor) {
            (true, 3.., _) => Glsl::Es300,
            (true, ..) => Glsl::Es100,
            (false, 2.., _) | (false, 1, 40..) => Glsl::Gl140,
            (false, ..) => Glsl::Gl120,
        }
    }
    fn old(self) -> bool {
        matches!(self, Glsl::Gl120 | Glsl::Es100)
    }
    /// Вершинний і піксельний шейдери цією мовою.
    fn sources(self) -> [(u32, String); 2] {
        // точність однакова в обох шейдерах: інакше спільна змінна size не зв'яжеться
        let es = "#ifdef GL_FRAGMENT_PRECISION_HIGH\nprecision highp float;\n#else\nprecision mediump float;\n#endif\n";
        let head = match self {
            Glsl::Gl120 => "#version 120\n".to_owned(),
            Glsl::Gl140 => "#version 140\n".to_owned(),
            Glsl::Es100 => format!("#version 100\n{es}"),
            Glsl::Es300 => "#version 300 es\nprecision highp float;\n".to_owned(),
        };
        let (input, output, result) = if self.old() { ("attribute", "", "gl_FragColor") } else { ("in", "out vec4 c; ", "c") };
        let vertex = format!(
            "{head}{input} vec2 p; uniform vec4 place; uniform vec4 turn; uniform float size; \
             void main() {{ vec2 q = turn.xy * p.x + turn.zw * p.y; gl_Position = vec4(q * place.xy + place.zw, 0.0, 1.0); gl_PointSize = max(size, 1.0); }}"
        );
        let fragment =
            format!("{head}uniform vec4 color; uniform float size; {output}void main() {{ if (size > 0.0 && length(gl_PointCoord - 0.5) > 0.5) discard; {result} = color; }}");
        [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)]
    }
}

/// Вмикає `gl_PointCoord` у старому OpenGL; у новому його не треба вмикати, а в glow цієї сталої немає.
const POINT_SPRITE: u32 = 0x8861;

pub struct Gpu {
    program: glow::Program,
    /// Буфер, запам'ятований для нього стан (де відеокарта таке вміє) і версія Mesh, яка в буфері лежить.
    buffers: Vec<(Option<glow::VertexArray>, glow::Buffer, u64)>,
    /// Старий OpenGL або режим сумісності: без цього кружечки точок лишаються квадратами.
    sprites: bool,
}

/// Звідки брати точки для наступного малювання.
unsafe fn point_source(gl: &glow::Context, buffer: glow::Buffer) {
    unsafe {
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
    }
}

impl Gpu {
    pub unsafe fn new(gl: &glow::Context, count: usize) -> Result<Gpu, String> {
        unsafe {
            let (version, glsl) = (gl.version(), Glsl::of(&gl.get_parameter_string(glow::SHADING_LANGUAGE_VERSION)));
            let newer = |major, minor| (version.major, version.minor) >= (major, minor);
            // режим відеокарти можна спитати лише з OpenGL 3.2; старіший завжди «сумісний»
            let sprites = !version.is_embedded && !(newer(3, 2) && gl.get_parameter_i32(glow::CONTEXT_PROFILE_MASK) as u32 & glow::CONTEXT_CORE_PROFILE_BIT != 0);
            let program = gl.create_program()?;
            for (kind, source) in glsl.sources() {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, &source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
            }
            gl.bind_attrib_location(program, 0, "p");
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            let mut buffers = Vec::new();
            for _ in 0..count {
                let buffer = gl.create_buffer()?;
                // до OpenGL 3 стан буфера запам'ятати нема де (сама функція може бути відсутня): задаємо його перед кожним малюванням
                let vao = if newer(3, 0) { Some(gl.create_vertex_array()?) } else { None };
                if vao.is_some() {
                    gl.bind_vertex_array(vao);
                    point_source(gl, buffer);
                }
                buffers.push((vao, buffer, 0));
            }
            if newer(3, 0) {
                gl.bind_vertex_array(None);
            }
            Ok(Gpu { program, buffers, sprites })
        }
    }

    pub unsafe fn draw(&mut self, gl: &glow::Context, batches: &[Batch], ppp: f32) {
        unsafe {
            gl.use_program(Some(self.program));
            let at = |name| gl.get_uniform_location(self.program, name);
            let (place, turn, color, size) = (at("place"), at("turn"), at("color"), at("size"));
            let desktop = !gl.version().is_embedded;
            if self.sprites {
                gl.enable(POINT_SPRITE);
            }
            for (b, (vao, buffer, version)) in batches.iter().zip(&mut self.buffers) {
                if b.draws.is_empty() {
                    continue;
                }
                if *version != b.mesh.version {
                    let bytes = std::slice::from_raw_parts(b.mesh.points.as_ptr().cast::<u8>(), std::mem::size_of_val(&b.mesh.points[..]));
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(*buffer));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
                    *version = b.mesh.version;
                }
                match vao {
                    Some(_) => gl.bind_vertex_array(*vao),
                    None => point_source(gl, *buffer),
                }
                let (mode, dot) = if let Look::Dots(s) = b.look { (glow::POINTS, s * ppp) } else { (glow::LINES, 0.0) };
                gl.uniform_1_f32(size.as_ref(), dot);
                gl.uniform_4_f32_slice(turn.as_ref(), &b.turn);
                if desktop && dot > 0.0 {
                    gl.enable(glow::PROGRAM_POINT_SIZE);
                }
                let mut view = [0; 4];
                gl.get_parameter_i32_slice(glow::VIEWPORT, &mut view);
                let shifts: &[(f32, f32)] = if b.look == Look::Thick { &[(-1., 0.), (1., 0.), (0., -1.), (0., 1.)] } else { &[(0., 0.)] };
                for (x, y) in shifts {
                    let px = |n: f32, side: i32| n * ppp * 2.0 / side.max(1) as f32;
                    let [kx, ky, dx, dy] = b.place;
                    gl.uniform_4_f32_slice(place.as_ref(), &[kx, ky, dx + px(*x, view[2]), dy + px(*y, view[3])]);
                    for (c, (start, count)) in &b.draws {
                        gl.uniform_4_f32_slice(color.as_ref(), &c.to_array().map(|v| v as f32 / 255.0));
                        gl.draw_arrays(mode, *start, *count);
                    }
                }
                if desktop && dot > 0.0 {
                    gl.disable(glow::PROGRAM_POINT_SIZE);
                }
            }
            if self.sprites {
                gl.disable(POINT_SPRITE);
            }
            if self.buffers.iter().any(|b| b.0.is_some()) {
                gl.bind_vertex_array(None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_language_follows_the_video_card() {
        for (version, want) in [
            ("4.60 NVIDIA", Glsl::Gl140),
            ("4.10", Glsl::Gl140),
            ("1.40", Glsl::Gl140),
            ("1.30", Glsl::Gl120),
            ("1.20", Glsl::Gl120),
            ("1.10 Mesa", Glsl::Gl120),
            ("OpenGL ES GLSL ES 3.20", Glsl::Es300),
            ("OpenGL ES GLSL ES 1.00", Glsl::Es100),
            ("", Glsl::Gl120),
            ("невідомо", Glsl::Gl120),
        ] {
            assert_eq!(Glsl::of(version), want, "{version}");
        }
    }

    /// Старій мові — лише її слова: одне `in` чи `out` — і на OpenGL 2.1 полотно порожнє.
    #[test]
    fn old_cards_get_old_shaders() {
        let words = |text: &str| text.split(|c: char| !c.is_alphanumeric() && c != '_').map(str::to_owned).collect::<Vec<_>>();
        for glsl in [Glsl::Gl120, Glsl::Gl140, Glsl::Es100, Glsl::Es300] {
            let [(_, vertex), (_, fragment)] = glsl.sources();
            let has = |text: &str, word: &str| words(text).iter().any(|w| w == word);
            assert!(vertex.starts_with("#version ") && fragment.starts_with("#version "), "{glsl:?}");
            assert_eq!(has(&vertex, "attribute") && has(&fragment, "gl_FragColor"), glsl.old(), "{glsl:?}");
            assert_eq!(has(&vertex, "in") && has(&fragment, "out"), !glsl.old(), "{glsl:?}");
            // у шейдерах для телефонних відеокарт точність треба назвати
            assert_eq!(has(&fragment, "precision"), matches!(glsl, Glsl::Es100 | Glsl::Es300), "{glsl:?}");
        }
    }
}
