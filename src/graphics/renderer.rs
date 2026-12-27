//! A small batched GLES2 renderer: rounded rectangles (with optional borders and vertical
//! gradients), textured quads for images and icons, and text from the glyph atlas.
//!
//! Everything is drawn in logical 1920×1080 coordinates and scaled to the drawable size.
use super::text::{ATLAS, FontWeight, Fonts};
use std::ffi::CString;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

impl Color {
    pub const fn rgb(hex: u32) -> Self {
        Self(
            ((hex >> 16) & 0xff) as f32 / 255.,
            ((hex >> 8) & 0xff) as f32 / 255.,
            (hex & 0xff) as f32 / 255.,
            1.,
        )
    }

    pub const fn alpha(self, a: f32) -> Self {
        Self(self.0, self.1, self.2, self.3 * a)
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Self(
            l(self.0, other.0),
            l(self.1, other.1),
            l(self.2, other.2),
            l(self.3, other.3),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn inset(self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, self.w - 2. * d, self.h - 2. * d)
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn intersects(self, other: Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texture {
    pub id: u32,
    pub width: u32,
    pub height: u32,
    /// Average colour of the left third of the picture (set by the image cache; black for
    /// textures that are not pictures). Cards use it to blend into their art.
    pub edge: [u8; 3],
}

const FLOATS: usize = 15;
const MAX_QUADS: usize = 4096;

const VERTEX: &str = "#version 100
attribute vec2 a_pos;
attribute vec2 a_uv;
attribute vec4 a_color;
attribute vec2 a_local;
attribute vec4 a_shape;
uniform vec2 u_size;
varying vec2 v_uv;
varying vec4 v_color;
varying vec2 v_local;
varying vec4 v_shape;
void main() {
  v_uv = a_uv;
  v_color = a_color;
  v_local = a_local;
  v_shape = a_shape;
  gl_Position = vec4(a_pos.x / u_size.x * 2.0 - 1.0, 1.0 - a_pos.y / u_size.y * 2.0, 0.0, 1.0);
}
";

const FRAGMENT: &str = "#version 100
precision mediump float;
uniform sampler2D u_tex;
varying vec2 v_uv;
varying vec4 v_color;
varying vec2 v_local;
varying vec4 v_shape;
void main() {
  vec2 half_size = v_shape.xy;
  float radius = v_shape.z;
  float border = v_shape.w;
  vec2 q = abs(v_local) - half_size + radius;
  float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
  float a = clamp(0.5 - d, 0.0, 1.0);
  if (border > 0.0) {
    a *= clamp(0.5 + d + border, 0.0, 1.0);
  }
  vec4 t = texture2D(u_tex, v_uv);
  gl_FragColor = vec4(t.rgb * v_color.rgb, t.a * v_color.a * a);
}
";

/// A run of quads drawn with one texture and one clip.
struct Batch {
    texture: u32,
    first: usize,
    quads: usize,
    scissor: Option<[i32; 4]>,
}

pub struct Renderer {
    program: u32,
    vbo: u32,
    ibo: u32,
    u_size: i32,
    /// Every vertex of the frame so far; sent to the graphics chip once, in `execute`.
    verts: Vec<f32>,
    /// The runs of quads in `verts` that share a texture and clip, in drawing order.
    batches: Vec<Batch>,
    /// How many quads of `verts` already belong to a batch.
    closed: usize,
    /// The clip that new batches are recorded with, and the one the chip currently has.
    scissor: Option<[i32; 4]>,
    gl_scissor: Option<[i32; 4]>,
    bound: u32,
    white: Texture,
    atlas: Texture,
    pub fonts: Fonts,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// The scale of the window itself, before any view zoom.
    base: f32,
    /// Where the view's origin is, in physical pixels.
    shift: (f32, f32),
    pub width: u32,
    pub height: u32,
    clips: Vec<Rect>,
    /// A blurred, shrunken copy of the screen, taken by [`Renderer::snapshot_backdrop`].
    backdrop: Option<Texture>,
}

fn compile(kind: u32, source: &str) -> Result<u32, String> {
    // SAFETY: plain GL calls on the current context with valid pointers.
    unsafe {
        let shader = gl::CreateShader(kind);
        let c = CString::new(source).map_err(|e| e.to_string())?;
        gl::ShaderSource(shader, 1, &c.as_ptr(), std::ptr::null());
        gl::CompileShader(shader);
        let mut ok = 0;
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut log = vec![0u8; 2048];
            let mut len = 0;
            gl::GetShaderInfoLog(shader, 2048, &mut len, log.as_mut_ptr().cast());
            log.truncate(len.max(0) as usize);
            return Err(format!("Shader: {}", String::from_utf8_lossy(&log)));
        }
        Ok(shader)
    }
}

impl Renderer {
    pub fn new(fonts: Fonts) -> Result<Self, String> {
        let vs = compile(gl::VERTEX_SHADER, VERTEX)?;
        let fs = compile(gl::FRAGMENT_SHADER, FRAGMENT)?;
        // SAFETY: GL calls on the current context; buffers sized from the constants above.
        unsafe {
            let program = gl::CreateProgram();
            gl::AttachShader(program, vs);
            gl::AttachShader(program, fs);
            for (i, name) in ["a_pos", "a_uv", "a_color", "a_local", "a_shape"]
                .iter()
                .enumerate()
            {
                let c = CString::new(*name).unwrap();
                gl::BindAttribLocation(program, i as u32, c.as_ptr());
            }
            gl::LinkProgram(program);
            let mut ok = 0;
            gl::GetProgramiv(program, gl::LINK_STATUS, &mut ok);
            if ok == 0 {
                return Err("Shader program failed to link".into());
            }
            let u_size = gl::GetUniformLocation(program, c"u_size".as_ptr());
            let u_tex = gl::GetUniformLocation(program, c"u_tex".as_ptr());
            gl::UseProgram(program);
            gl::Uniform1i(u_tex, 0);

            let mut vbo = 0;
            gl::GenBuffers(1, &mut vbo);
            gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (MAX_QUADS * 4 * FLOATS * 4) as isize,
                std::ptr::null(),
                gl::DYNAMIC_DRAW,
            );
            let mut indices = Vec::with_capacity(MAX_QUADS * 6);
            for q in 0..MAX_QUADS as u16 {
                let b = q * 4;
                indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
            }
            let mut ibo = 0;
            gl::GenBuffers(1, &mut ibo);
            gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, ibo);
            gl::BufferData(
                gl::ELEMENT_ARRAY_BUFFER,
                (indices.len() * 2) as isize,
                indices.as_ptr().cast(),
                gl::STATIC_DRAW,
            );
            gl::Enable(gl::BLEND);
            gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            gl::Disable(gl::DEPTH_TEST);
            gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);

            let white = upload_rgba(1, 1, &[255, 255, 255, 255]);
            let atlas = upload_rgba(ATLAS as u32, ATLAS as u32, &vec![0; ATLAS * ATLAS * 4]);
            Ok(Self {
                program,
                vbo,
                ibo,
                u_size,
                verts: Vec::with_capacity(MAX_QUADS * 4 * FLOATS),
                batches: Vec::new(),
                closed: 0,
                scissor: None,
                gl_scissor: None,
                bound: 0,
                white,
                atlas,
                fonts,
                scale: 1.,
                base: 1.,
                shift: (0., 0.),
                width: 1920,
                height: 1080,
                clips: Vec::new(),
                backdrop: None,
            })
        }
    }

    pub fn begin(&mut self, width: u32, height: u32, clear: Color) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.base = (width as f32 / 1920.).min(height as f32 / 1080.);
        self.scale = self.base;
        self.shift = (0., 0.);
        self.clips.clear();
        self.verts.clear();
        self.batches.clear();
        self.closed = 0;
        self.scissor = None;
        self.gl_scissor = None;
        // SAFETY: GL calls on the current context.
        unsafe {
            gl::Viewport(0, 0, width as i32, height as i32);
            gl::Disable(gl::SCISSOR_TEST);
            gl::ClearColor(clear.0, clear.1, clear.2, 1.);
            gl::Clear(gl::COLOR_BUFFER_BIT);
            gl::UseProgram(self.program);
            gl::Uniform2f(self.u_size, width as f32, height as f32);
        }
    }

    /// Draws what follows shrunk by `zoom` and moved by (`dx`, `dy`) logical pixels, until
    /// `reset_view`. Used to make room for the side menu while it is wide. Call it with no clip
    /// active.
    pub fn set_view(&mut self, zoom: f32, dx: f32, dy: f32) {
        self.scale = self.base * zoom;
        self.shift = (dx * self.base, dy * self.base);
    }

    pub fn reset_view(&mut self) {
        self.set_view(1., 0., 0.);
    }

    pub fn end(&mut self) {
        self.flush();
        self.execute();
    }

    /// Closes the run of quads drawn so far; nothing reaches the graphics chip yet.
    fn flush(&mut self) {
        let total = self.verts.len() / (FLOATS * 4);
        if total > self.closed {
            self.batches.push(Batch {
                texture: self.bound,
                first: self.closed,
                quads: total - self.closed,
                scissor: self.scissor,
            });
            self.closed = total;
        }
    }

    /// Sends the whole frame's vertices to the graphics chip in one upload and draws every run.
    /// One upload per frame, instead of one per texture change, keeps the processor from
    /// waiting for the chip to finish with the buffer each time.
    fn execute(&mut self) {
        self.flush();
        if self.batches.is_empty() {
            self.verts.clear();
            self.closed = 0;
            return;
        }
        let quad_bytes = FLOATS * 4 * 4;
        // SAFETY: the buffers belong to this renderer, `verts` outlives the upload, and every
        // batch lies inside it with at most MAX_QUADS quads, which the index buffer covers.
        unsafe {
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vbo);
            gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, self.ibo);
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (self.verts.len() * 4) as isize,
                self.verts.as_ptr().cast(),
                gl::STREAM_DRAW,
            );
            let stride = (FLOATS * 4) as i32;
            let layout = [
                (0u32, 2i32, 0usize),
                (1, 2, 2),
                (2, 4, 4),
                (3, 2, 8),
                (4, 4, 10),
            ];
            for index in 0..5 {
                gl::EnableVertexAttribArray(index);
            }
            let mut texture = u32::MAX;
            for batch in &self.batches {
                if batch.scissor != self.gl_scissor {
                    match batch.scissor {
                        Some([x, y, w, h]) => {
                            gl::Enable(gl::SCISSOR_TEST);
                            gl::Scissor(x, y, w, h);
                        }
                        None => gl::Disable(gl::SCISSOR_TEST),
                    }
                    self.gl_scissor = batch.scissor;
                }
                if batch.texture != texture {
                    gl::BindTexture(gl::TEXTURE_2D, batch.texture);
                    texture = batch.texture;
                }
                let base = batch.first * quad_bytes;
                for (index, size, offset) in layout {
                    gl::VertexAttribPointer(
                        index,
                        size,
                        gl::FLOAT,
                        gl::FALSE,
                        stride,
                        (base + offset * 4) as *const _,
                    );
                }
                gl::DrawElements(
                    gl::TRIANGLES,
                    (batch.quads * 6) as i32,
                    gl::UNSIGNED_SHORT,
                    std::ptr::null(),
                );
            }
            gl::BindTexture(gl::TEXTURE_2D, self.bound);
        }
        self.verts.clear();
        self.batches.clear();
        self.closed = 0;
    }

    fn bind(&mut self, texture: u32) {
        if self.bound != texture {
            self.flush();
            self.bound = texture;
        }
        if self.verts.len() / (FLOATS * 4) - self.closed >= MAX_QUADS {
            self.flush();
        }
    }

    /// One quad in physical pixels. `shape` is (radius, border) in physical pixels.
    #[allow(clippy::too_many_arguments)]
    fn quad(
        &mut self,
        texture: u32,
        p: Rect,
        uv: Rect,
        top: Color,
        bottom: Color,
        radius: f32,
        border: f32,
    ) {
        self.quad4(texture, p, uv, [top, top, bottom, bottom], radius, border);
    }

    /// One quad with a colour per corner (top-left, top-right, bottom-right, bottom-left).
    fn quad4(
        &mut self,
        texture: u32,
        p: Rect,
        uv: Rect,
        colors: [Color; 4],
        radius: f32,
        border: f32,
    ) {
        self.quad_shaped(texture, p, p, uv, colors, radius, border);
    }

    /// Draws only the part `p` of a rounded shape that fills `shape`. Pieces of one shape share
    /// its outline, so the outline of a big card can be drawn without shading its inside.
    #[allow(clippy::too_many_arguments)]
    fn quad_shaped(
        &mut self,
        texture: u32,
        p: Rect,
        shape: Rect,
        uv: Rect,
        colors: [Color; 4],
        radius: f32,
        border: f32,
    ) {
        // Nothing to show: wholly see-through, or out of view.
        if colors.iter().all(|c| c.3 <= 0.002) || self.off_view(p) {
            return;
        }
        self.bind(texture);
        let (hw, hh) = (shape.w / 2., shape.h / 2.);
        let (cx, cy) = (shape.x + hw, shape.y + hh);
        let corners = [
            (p.x, p.y, uv.x, uv.y, colors[0], p.x - cx, p.y - cy),
            (
                p.right(),
                p.y,
                uv.right(),
                uv.y,
                colors[1],
                p.right() - cx,
                p.y - cy,
            ),
            (
                p.right(),
                p.bottom(),
                uv.right(),
                uv.bottom(),
                colors[2],
                p.right() - cx,
                p.bottom() - cy,
            ),
            (
                p.x,
                p.bottom(),
                uv.x,
                uv.bottom(),
                colors[3],
                p.x - cx,
                p.bottom() - cy,
            ),
        ];
        let radius = radius.min(hw).min(hh).max(0.);
        for (x, y, u, v, c, lx, ly) in corners {
            self.verts.extend_from_slice(&[
                x, y, u, v, c.0, c.1, c.2, c.3, lx, ly, hw, hh, radius, border, 0.,
            ]);
        }
    }

    /// True when a quad (physical pixels) lies wholly outside the screen or the active clip, so it
    /// can be skipped: scrolling pages carry many cards that are out of view.
    fn off_view(&self, p: Rect) -> bool {
        let mut view = Rect::new(0., 0., self.width as f32, self.height as f32);
        if let Some(clip) = self.clips.last() {
            let c = self.phys(*clip);
            let x = view.x.max(c.x);
            let y = view.y.max(c.y);
            view = Rect::new(
                x,
                y,
                (view.right().min(c.right()) - x).max(0.),
                (view.bottom().min(c.bottom()) - y).max(0.),
            );
        }
        p.right() <= view.x || p.x >= view.right() || p.bottom() <= view.y || p.y >= view.bottom()
    }

    fn phys(&self, r: Rect) -> Rect {
        let s = self.scale;
        Rect::new(
            r.x * s + self.shift.0,
            r.y * s + self.shift.1,
            r.w * s,
            r.h * s,
        )
    }

    pub fn fill(&mut self, r: Rect, color: Color) {
        self.rounded(r, 0., color);
    }

    pub fn rounded(&mut self, r: Rect, radius: f32, color: Color) {
        self.gradient(r, radius, color, color);
    }

    pub fn gradient(&mut self, r: Rect, radius: f32, top: Color, bottom: Color) {
        let p = self.phys(r);
        let id = self.white.id;
        self.quad(
            id,
            p,
            Rect::new(0., 0., 1., 1.),
            top,
            bottom,
            radius * self.scale,
            0.,
        );
    }

    /// One quad with free corners (physical pixels) and a colour per corner, for lines.
    fn free_quad(&mut self, c: [(f32, f32); 4], colors: [Color; 4]) {
        let id = self.white.id;
        self.bind(id);
        for ((x, y), col) in c.into_iter().zip(colors) {
            // A huge half size puts every pixel well inside the shape, so only the colours
            // decide how the quad looks.
            self.verts.extend_from_slice(&[
                x, y, 0., 0., col.0, col.1, col.2, col.3, 0., 0., 4000., 4000., 0., 0., 0.,
            ]);
        }
    }

    /// A smooth anti-aliased line through `pts` (logical pixels), `width` thick. Joins are
    /// mitred, so a finely sampled curve has no gaps or steps.
    pub fn polyline(&mut self, pts: &[(f32, f32)], width: f32, color: Color) {
        if pts.len() < 2 {
            return;
        }
        let s = self.scale;
        let p: Vec<(f32, f32)> = pts
            .iter()
            .map(|(x, y)| (x * s + self.shift.0, y * s + self.shift.1))
            .collect();
        let normal = |a: (f32, f32), b: (f32, f32)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = (dx * dx + dy * dy).sqrt().max(1e-4);
            (-dy / l, dx / l)
        };
        let last = p.len() - 1;
        let normals: Vec<(f32, f32)> = (0..p.len())
            .map(|i| {
                if i == 0 {
                    return normal(p[0], p[1]);
                }
                if i == last {
                    return normal(p[i - 1], p[i]);
                }
                let (a, b) = (normal(p[i - 1], p[i]), normal(p[i], p[i + 1]));
                let m = (a.0 + b.0, a.1 + b.1);
                let l = (m.0 * m.0 + m.1 * m.1).sqrt();
                if l < 1e-3 {
                    return a;
                }
                let m = (m.0 / l, m.1 / l);
                // Longer across a bend so the line keeps its thickness.
                let k = 1. / (m.0 * a.0 + m.1 * a.1).max(0.5);
                (m.0 * k, m.1 * k)
            })
            .collect();
        let half = (width * s / 2. - 0.5).max(0.5);
        let feather = 1.2;
        let clear = color.alpha(0.);
        let at = |i: usize, d: f32| (p[i].0 + normals[i].0 * d, p[i].1 + normals[i].1 * d);
        for i in 0..last {
            let j = i + 1;
            // Left fringe, the solid middle, right fringe.
            self.free_quad(
                [
                    at(i, -half - feather),
                    at(j, -half - feather),
                    at(j, -half),
                    at(i, -half),
                ],
                [clear, clear, color, color],
            );
            self.free_quad(
                [at(i, -half), at(j, -half), at(j, half), at(i, half)],
                [color; 4],
            );
            self.free_quad(
                [
                    at(i, half),
                    at(j, half),
                    at(j, half + feather),
                    at(i, half + feather),
                ],
                [color, color, clear, clear],
            );
        }
    }

    /// A left-to-right gradient.
    pub fn gradient_h(&mut self, r: Rect, radius: f32, left: Color, right: Color) {
        let p = self.phys(r);
        let id = self.white.id;
        self.quad4(
            id,
            p,
            Rect::new(0., 0., 1., 1.),
            [left, right, right, left],
            radius * self.scale,
            0.,
        );
    }

    /// A rounded outline of `width` logical pixels drawn inside `r`.
    pub fn border(&mut self, r: Rect, radius: f32, width: f32, color: Color) {
        let p = self.phys(r);
        let id = self.white.id;
        let radius = (radius * self.scale).min(p.w / 2.).min(p.h / 2.).max(0.);
        let line = (width * self.scale).max(1.);
        let uv = Rect::new(0., 0., 1., 1.);
        let colors = [color; 4];
        // Only the ring is visible, so draw just the four corners and four edges around it
        // instead of shading the whole inside of the card for nothing.
        let m = radius.max(line).ceil() + 1.;
        let edge = line.ceil() + 1.;
        if p.w < 2. * m + 2. || p.h < 2. * m + 2. {
            self.quad4(id, p, uv, colors, radius, line);
            return;
        }
        let pieces = [
            Rect::new(p.x, p.y, m, m),
            Rect::new(p.right() - m, p.y, m, m),
            Rect::new(p.x, p.bottom() - m, m, m),
            Rect::new(p.right() - m, p.bottom() - m, m, m),
            Rect::new(p.x + m, p.y, p.w - 2. * m, edge),
            Rect::new(p.x + m, p.bottom() - edge, p.w - 2. * m, edge),
            Rect::new(p.x, p.y + m, edge, p.h - 2. * m),
            Rect::new(p.right() - edge, p.y + m, edge, p.h - 2. * m),
        ];
        for piece in pieces {
            self.quad_shaped(id, piece, p, uv, colors, radius, line);
        }
    }

    /// The part of `texture` that cover-fits `r`, in texture coordinates.
    fn cover(texture: Texture, r: Rect) -> Rect {
        let (tw, th) = (texture.width.max(1) as f32, texture.height.max(1) as f32);
        let target = r.w / r.h.max(1.);
        let source = tw / th;
        if source > target {
            let w = target / source;
            Rect::new((1. - w) / 2., 0., w, 1.)
        } else {
            let h = source / target;
            Rect::new(0., (1. - h) / 2., 1., h)
        }
    }

    /// Draws a texture into `r`, cropping it to cover the rectangle without stretching.
    pub fn image(&mut self, texture: Texture, r: Rect, radius: f32, tint: Color) {
        let uv = Self::cover(texture, r);
        let p = self.phys(r);
        self.quad(texture.id, p, uv, tint, tint, radius * self.scale, 0.);
    }

    /// Like [`Renderer::image`], but the tint runs from `top` to `bottom`, so a picture can fade
    /// into the page without drawing it in strips.
    pub fn image_fade(&mut self, texture: Texture, r: Rect, top: Color, bottom: Color) {
        let uv = Self::cover(texture, r);
        let p = self.phys(r);
        self.quad(texture.id, p, uv, top, bottom, 0., 0.);
    }

    /// Draws only `part` of what [`Renderer::image`] would draw into `frame`: a window onto the
    /// picture, for frosted glass over it (use a blurred copy of the picture).
    pub fn image_part(
        &mut self,
        texture: Texture,
        frame: Rect,
        part: Rect,
        radius: f32,
        tint: Color,
    ) {
        let all = Self::cover(texture, frame);
        let (fx, fy) = ((part.x - frame.x) / frame.w, (part.y - frame.y) / frame.h);
        let uv = Rect::new(
            all.x + all.w * fx,
            all.y + all.h * fy,
            all.w * part.w / frame.w,
            all.h * part.h / frame.h,
        );
        let p = self.phys(part);
        self.quad(texture.id, p, uv, tint, tint, radius * self.scale, 0.);
    }

    /// Draws a texture stretched to `r` (icons are square, so this keeps their shape).
    pub fn icon(&mut self, texture: Texture, r: Rect, tint: Color) {
        let p = self.phys(r);
        self.quad(texture.id, p, Rect::new(0., 0., 1., 1.), tint, tint, 0., 0.);
    }

    pub fn push_clip(&mut self, r: Rect) {
        let r = match self.clips.last() {
            Some(outer) => {
                let x = r.x.max(outer.x);
                let y = r.y.max(outer.y);
                Rect::new(
                    x,
                    y,
                    (r.right().min(outer.right()) - x).max(0.),
                    (r.bottom().min(outer.bottom()) - y).max(0.),
                )
            }
            None => r,
        };
        self.clips.push(r);
        self.apply_clip();
    }

    pub fn pop_clip(&mut self) {
        self.clips.pop();
        self.apply_clip();
    }

    fn apply_clip(&mut self) {
        self.flush();
        let clip = self.clips.last().map(|r| self.phys(*r));
        self.scissor = clip.map(|p| {
            [
                p.x.floor() as i32,
                (self.height as f32 - p.bottom()).floor() as i32,
                p.w.ceil() as i32,
                p.h.ceil() as i32,
            ]
        });
    }

    pub fn current_clip(&self) -> Option<Rect> {
        self.clips.last().copied()
    }

    fn px(&self, size: f32) -> u16 {
        (size * self.scale).round().clamp(6., 400.) as u16
    }

    /// Width of `text` in logical pixels.
    pub fn measure(&self, text: &str, size: f32, weight: FontWeight) -> f32 {
        self.fonts.measure(text, weight, self.px(size)) / self.scale
    }

    /// Shortens `text` with an ellipsis so it fits `max_width` logical pixels.
    pub fn fit(&self, text: &str, size: f32, weight: FontWeight, max_width: f32) -> String {
        if self.measure(text, size, weight) <= max_width {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let candidate: String = chars[..mid].iter().collect::<String>() + "…";
            if self.measure(&candidate, size, weight) <= max_width {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let mut out: String = chars[..lo].iter().collect::<String>();
        out = out.trim_end().to_owned();
        out.push('…');
        out
    }

    /// Draws text with its top at `y`. Returns the width in logical pixels.
    pub fn text(
        &mut self,
        x: f32,
        y: f32,
        text: &str,
        size: f32,
        weight: FontWeight,
        color: Color,
    ) -> f32 {
        let px = self.px(size);
        let mut glyphs = self.layout(text, weight, px);
        if self.fonts.reset {
            // The atlas was recycled mid-string: draw what is queued with the old atlas, then
            // lay this string out again against the fresh one.
            // Glyphs queued after the reset stay pending; ones from before it are rasterised
            // again by the second layout.
            self.fonts.reset = false;
            self.execute();
            glyphs = self.layout(text, weight, px);
            self.fonts.reset = false;
        }
        self.upload_glyphs();
        let ascent = self.fonts.ascent(weight, px as f32);
        let origin_x = (x * self.scale + self.shift.0).round();
        let baseline = (y * self.scale + self.shift.1 + ascent).round();
        let atlas = self.atlas.id;
        let inv = 1. / ATLAS as f32;
        let mut width = 0.;
        for (pen, glyph) in &glyphs {
            if glyph.w > 0 {
                let p = Rect::new(
                    origin_x + pen + glyph.left,
                    baseline + glyph.top,
                    glyph.w as f32,
                    glyph.h as f32,
                );
                let uv = Rect::new(
                    glyph.ax as f32 * inv,
                    glyph.ay as f32 * inv,
                    glyph.w as f32 * inv,
                    glyph.h as f32 * inv,
                );
                // Large half-size so the SDF never clips glyphs.
                self.quad_text(atlas, p, uv, color);
            }
            width = pen + glyph.advance;
        }
        width / self.scale
    }

    fn quad_text(&mut self, atlas: u32, p: Rect, uv: Rect, color: Color) {
        if self.off_view(p) {
            return;
        }
        self.bind(atlas);
        let corners = [
            (p.x, p.y, uv.x, uv.y),
            (p.right(), p.y, uv.right(), uv.y),
            (p.right(), p.bottom(), uv.right(), uv.bottom()),
            (p.x, p.bottom(), uv.x, uv.bottom()),
        ];
        for (x, y, u, v) in corners {
            self.verts.extend_from_slice(&[
                x, y, u, v, color.0, color.1, color.2, color.3, 0., 0., 1e5, 1e5, 0., 0., 0.,
            ]);
        }
    }

    fn layout(
        &mut self,
        text: &str,
        weight: FontWeight,
        px: u16,
    ) -> Vec<(f32, super::text::Glyph)> {
        let mut pen = 0f32;
        let mut previous = None;
        let mut out = Vec::with_capacity(text.len());
        for c in text.chars() {
            if let Some(p) = previous {
                pen += self.fonts.kern(weight, p, c, px as f32);
            }
            let glyph = self.fonts.glyph(weight, c, px);
            out.push((pen.round(), glyph));
            pen += glyph.advance;
            previous = Some(c);
        }
        out
    }

    fn upload_glyphs(&mut self) {
        if self.fonts.pending.is_empty() {
            return;
        }
        // SAFETY: each upload stays within the atlas bounds checked by `Fonts::glyph`.
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, self.atlas.id);
            for (x, y, w, h, coverage) in self.fonts.pending.drain(..) {
                let mut rgba = Vec::with_capacity(coverage.len() * 4);
                for a in coverage {
                    rgba.extend_from_slice(&[255, 255, 255, a]);
                }
                gl::TexSubImage2D(
                    gl::TEXTURE_2D,
                    0,
                    x as i32,
                    y as i32,
                    w as i32,
                    h as i32,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    rgba.as_ptr().cast(),
                );
            }
            gl::BindTexture(gl::TEXTURE_2D, self.bound);
        }
    }

    /// Takes what has been drawn this frame, shrinks it to an eighth and blurs it, to be drawn
    /// as frosted glass by [`Renderer::draw_backdrop`]. It reads the screen back once, so call it
    /// once when a page that wants the blur opens, not every frame.
    pub fn snapshot_backdrop(&mut self) {
        // What is queued has to reach the screen before it can be read.
        self.execute();
        let (w, h) = (self.width as usize, self.height as usize);
        let mut full = vec![0u8; w * h * 4];
        // SAFETY: `full` holds width × height × 4 bytes, the size of the read.
        unsafe {
            gl::PixelStorei(gl::PACK_ALIGNMENT, 1);
            gl::ReadPixels(
                0,
                0,
                w as i32,
                h as i32,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                full.as_mut_ptr().cast(),
            );
        }
        let (small, tw, th) = shrink(&full, w, h, 8);
        let mut small = small;
        blur(&mut small, tw, th, 3, 3);
        let texture = upload_rgba(tw as u32, th as u32, &small);
        // SAFETY: restore the batch's texture binding.
        unsafe { gl::BindTexture(gl::TEXTURE_2D, self.bound) };
        if let Some(old) = self.backdrop.replace(texture) {
            // SAFETY: deleting a texture name this renderer created.
            unsafe { gl::DeleteTextures(1, &old.id) };
        }
    }

    /// Draws the blurred copy over the whole screen, darkened by `shade` (1 leaves it as is).
    /// False when there is none, so the caller can fall back to a plain tint.
    pub fn draw_backdrop(&mut self, shade: f32) -> bool {
        let Some(texture) = self.backdrop else {
            return false;
        };
        self.icon(
            texture,
            Rect::new(0., 0., 1920., 1080.),
            Color(shade, shade, shade, 1.),
        );
        true
    }

    pub fn upload(&mut self, width: u32, height: u32, rgba: &[u8]) -> Texture {
        let texture = upload_rgba(width, height, rgba);
        // SAFETY: restore the batch's texture binding.
        unsafe { gl::BindTexture(gl::TEXTURE_2D, self.bound) };
        texture
    }

    pub fn delete(&mut self, texture: Texture) {
        // Queued quads may still use it, so draw them before it goes.
        self.execute();
        if self.bound == texture.id {
            self.bound = 0;
        }
        // SAFETY: deleting a texture name this renderer created.
        unsafe { gl::DeleteTextures(1, &texture.id) };
    }
}

/// The picture with each `factor` × `factor` block averaged into one pixel, and flipped so the
/// top row comes first (the screen is read from the bottom up).
fn shrink(rgba: &[u8], w: usize, h: usize, factor: usize) -> (Vec<u8>, usize, usize) {
    let (tw, th) = ((w / factor).max(1), (h / factor).max(1));
    let mut out = vec![0u8; tw * th * 4];
    for ty in 0..th {
        // Row 0 of the result is the top of the screen, which is the last row read.
        let sy0 = h.saturating_sub((ty + 1) * factor);
        for tx in 0..tw {
            let mut sum = [0u32; 4];
            let mut n = 0;
            for sy in sy0..(sy0 + factor).min(h) {
                for sx in tx * factor..((tx + 1) * factor).min(w) {
                    let i = (sy * w + sx) * 4;
                    for (c, total) in sum.iter_mut().enumerate() {
                        *total += u32::from(rgba[i + c]);
                    }
                    n += 1;
                }
            }
            let o = (ty * tw + tx) * 4;
            for (c, total) in sum.iter().enumerate() {
                out[o + c] = (total / n.max(1)) as u8;
            }
            out[o + 3] = 255;
        }
    }
    (out, tw, th)
}

/// Blurs the picture in place with `passes` box blurs of `radius` pixels in each direction,
/// which together come close to a Gaussian blur.
#[allow(clippy::needless_range_loop)]
fn blur(rgba: &mut [u8], w: usize, h: usize, radius: usize, passes: usize) {
    let mut line = vec![[0u8; 3]; w.max(h)];
    for _ in 0..passes {
        for horizontal in [true, false] {
            let (outer, inner) = if horizontal { (h, w) } else { (w, h) };
            for o in 0..outer {
                let at = |i: usize| {
                    if horizontal {
                        (o * w + i) * 4
                    } else {
                        (i * w + o) * 4
                    }
                };
                for i in 0..inner {
                    let p = at(i);
                    line[i] = [rgba[p], rgba[p + 1], rgba[p + 2]];
                }
                for i in 0..inner {
                    let (from, to) = (i.saturating_sub(radius), (i + radius).min(inner - 1));
                    let n = (to - from + 1) as u32;
                    let mut sum = [0u32; 3];
                    for px in &line[from..=to] {
                        for c in 0..3 {
                            sum[c] += u32::from(px[c]);
                        }
                    }
                    let p = at(i);
                    for c in 0..3 {
                        rgba[p + c] = (sum[c] / n) as u8;
                    }
                }
            }
        }
    }
}

fn upload_rgba(width: u32, height: u32, rgba: &[u8]) -> Texture {
    let mut id = 0;
    // SAFETY: `rgba` holds width × height × 4 bytes.
    unsafe {
        gl::GenTextures(1, &mut id);
        gl::BindTexture(gl::TEXTURE_2D, id);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
        gl::TexImage2D(
            gl::TEXTURE_2D,
            0,
            gl::RGBA as i32,
            width as i32,
            height as i32,
            0,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            rgba.as_ptr().cast(),
        );
    }
    Texture {
        id,
        width,
        height,
        edge: [0, 0, 0],
    }
}

/// Re-exported so screens can name weights without reaching into `text`.
pub use super::text::FontWeight as Weight;

#[cfg(test)]
mod blur_tests {
    use super::{blur, shrink};

    #[test]
    fn shrinking_averages_blocks_and_puts_the_top_row_first() {
        // 2×2 screen read bottom-up: the bottom row is white, the top row black.
        let px = [
            255u8, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255,
        ];
        let (out, w, h) = shrink(&px, 2, 2, 1);
        assert_eq!((w, h), (2, 2));
        assert_eq!(
            out[0], 0,
            "the top of the picture is the last row that was read"
        );
        assert_eq!(out[2 * 4], 255);
        let (one, w, h) = shrink(&px, 2, 2, 2);
        assert_eq!((w, h, one[0]), (1, 1, 127));
    }

    #[test]
    fn blurring_spreads_a_spot_and_keeps_a_flat_colour() {
        let mut flat = vec![100u8; 9 * 9 * 4];
        blur(&mut flat, 9, 9, 2, 2);
        assert!(flat.iter().all(|v| *v == 100));
        let mut spot = vec![0u8; 9 * 9 * 4];
        let centre = (4 * 9 + 4) * 4;
        spot[centre] = 255;
        blur(&mut spot, 9, 9, 1, 1);
        assert!(spot[centre] < 255 && spot[centre] > 0);
        assert!(spot[centre + 4] > 0, "the neighbour picks some up");
    }
}
