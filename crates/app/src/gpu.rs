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

pub struct Gpu {
    program: glow::Program,
    /// Буфер і версія Mesh, яка в ньому лежить.
    buffers: Vec<(glow::VertexArray, glow::Buffer, u64)>,
}

impl Gpu {
    pub unsafe fn new(gl: &glow::Context, count: usize) -> Result<Gpu, String> {
        unsafe {
            let head = if gl.version().is_embedded { "#version 300 es\nprecision highp float;\n" } else { "#version 140\n" };
            let program = gl.create_program()?;
            let sources = [
                (
                    glow::VERTEX_SHADER,
                    "in vec2 p; uniform vec4 place; uniform vec4 turn; uniform float size; void main() { vec2 q = turn.xy * p.x + turn.zw * p.y; gl_Position = vec4(q * place.xy + place.zw, 0.0, 1.0); gl_PointSize = max(size, 1.0); }",
                ),
                (
                    glow::FRAGMENT_SHADER,
                    "uniform vec4 color; uniform float size; out vec4 c; void main() { if (size > 0.0 && length(gl_PointCoord - 0.5) > 0.5) discard; c = color; }",
                ),
            ];
            for (kind, source) in sources {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, &format!("{head}{source}"));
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
                let (vao, buffer) = (gl.create_vertex_array()?, gl.create_buffer()?);
                gl.bind_vertex_array(Some(vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
                gl.enable_vertex_attrib_array(0);
                gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
                buffers.push((vao, buffer, 0));
            }
            gl.bind_vertex_array(None);
            Ok(Gpu { program, buffers })
        }
    }

    pub unsafe fn draw(&mut self, gl: &glow::Context, batches: &[Batch], ppp: f32) {
        unsafe {
            gl.use_program(Some(self.program));
            let at = |name| gl.get_uniform_location(self.program, name);
            let (place, turn, color, size) = (at("place"), at("turn"), at("color"), at("size"));
            let desktop = !gl.version().is_embedded;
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
                gl.bind_vertex_array(Some(*vao));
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
            gl.bind_vertex_array(None);
        }
    }
}
