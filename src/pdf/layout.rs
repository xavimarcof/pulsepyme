//! Las piezas con las que se compone un PDF: texto que puede ocupar varias páginas, filas con sus
//! columnas alineadas, que nunca se parten, y el pie de cada página.
use genpdf::{
    Context, Element, Margins, Mm, PageDecorator, Position, RenderResult, Size,
    error::Error,
    render::Area,
    style::{Color, Style},
};
use std::collections::VecDeque;

pub const INK: Color = Color::Rgb(15, 43, 36);
pub const SOFT: Color = Color::Rgb(84, 100, 94);
const RULE: Color = Color::Rgb(201, 211, 206);

/// Letra de un tamaño, en el color de los documentos.
pub fn plain(size: u8) -> Style {
    Style::new().with_font_size(size).with_color(INK)
}
pub fn soft(size: u8) -> Style {
    Style::new().with_font_size(size).with_color(SOFT)
}
/// El texto como se puede pintar: lo que la letra no tiene saldría como un cuadradito. Lo pegado de Word trae
/// tabuladores y viñetas de otra letra; un emoji se queda sin dibujo. El texto guardado no se toca: el de un
/// contrato lleva su huella.
fn drawn(text: &str, has: impl Fn(char) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' => out.push(c),
            '\t' => out.push_str("    "),
            '\u{a0}' | '\u{202f}' | '\u{2007}' if !has(c) => out.push(' '),
            '\u{f0b7}' | '\u{f0a7}' | '\u{2023}' | '\u{25aa}' if !has(c) => out.push('•'),
            '\u{2010}' | '\u{2011}' if !has(c) => out.push('-'),
            '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ad}' => {}
            c if c.is_control() || !has(c) => {}
            c => out.push(c),
        }
    }
    out
}
/// Parte un texto en líneas que caben a lo ancho. Una palabra que no cabe entera se corta.
fn wrap(text: &str, style: Style, width: Mm, context: &Context) -> Vec<String> {
    let text = &drawn(text, |c| {
        let font = style.font(&context.font_cache);
        font.glyph_ids(&context.font_cache, [c]).first() != Some(&0)
    });
    let fits = |s: &str| style.str_width(&context.font_cache, s) <= width;
    let mut out = vec![];
    for line in text.lines() {
        let mut now = String::new();
        for word in line.split(' ') {
            let next = if now.is_empty() {
                word.to_owned()
            } else {
                format!("{now} {word}")
            };
            if fits(&next) {
                now = next;
                continue;
            }
            if !now.is_empty() {
                out.push(std::mem::take(&mut now))
            }
            for letter in word.chars() {
                now.push(letter);
                if now.chars().count() > 1 && !fits(&now) {
                    now.pop();
                    out.push(std::mem::replace(&mut now, letter.to_string()))
                }
            }
        }
        out.push(now)
    }
    out
}

// ── Texto ──

/// Un texto corrido. Si no cabe, sigue en la página siguiente.
pub struct Text {
    text: String,
    style: Style,
    left: Option<VecDeque<String>>,
}
pub fn text(text: impl Into<String>, style: Style) -> Text {
    Text {
        text: text.into(),
        style,
        left: None,
    }
}
impl Element for Text {
    fn render(
        &mut self,
        context: &Context,
        area: Area<'_>,
        style: Style,
    ) -> Result<RenderResult, Error> {
        let style = style.and(self.style);
        let width = area.size().width;
        let left = self
            .left
            .get_or_insert_with(|| wrap(&self.text, style, width, context).into());
        let mut y = Mm::from(0);
        while let Some(line) = left.front() {
            let at = Position::new(0, y);
            if !area.print_str(&context.font_cache, at, style, line)? {
                break;
            }
            left.pop_front();
            y += style.line_height(&context.font_cache)
        }
        Ok(RenderResult {
            size: Size::new(width, y),
            has_more: !left.is_empty(),
        })
    }
}

// ── Filas ──

/// Lo que va en una columna de una fila.
pub struct Cell {
    text: String,
    style: Style,
    right: bool,
}
pub fn left(text: impl Into<String>, style: Style) -> Cell {
    Cell {
        text: text.into(),
        style,
        right: false,
    }
}
pub fn right(text: impl Into<String>, style: Style) -> Cell {
    Cell {
        right: true,
        ..left(text, style)
    }
}
/// Filas con las mismas columnas. La que no cabe entera pasa a la página siguiente, donde se repite la
/// cabecera; la que no cabría en ninguna se parte.
pub struct Rows {
    /// Milímetros de cada columna. La de cero se queda con lo que sobra.
    widths: Vec<f64>,
    head: Vec<Cell>,
    rows: VecDeque<Vec<Cell>>,
    /// Aire por encima y por debajo de cada fila.
    gap: f64,
    ruled: bool,
    /// Todas juntas o ninguna.
    together: bool,
}
/// Más alto que esto no cabe ni en una página vacía: se parte y sigue en la siguiente.
const PAGE: f64 = 235.0;
impl Rows {
    pub fn new(widths: &[f64], rows: Vec<Vec<Cell>>) -> Self {
        Rows {
            widths: widths.to_vec(),
            head: vec![],
            rows: rows.into(),
            gap: 0.4,
            ruled: false,
            together: false,
        }
    }
    /// Con cabecera y una raya bajo cada fila.
    pub fn table(mut self, head: Vec<Cell>) -> Self {
        self.head = head;
        self.gap = 1.8;
        self.ruled = true;
        self
    }
    pub fn together(mut self) -> Self {
        self.together = true;
        self
    }
    fn columns(&self, total: Mm) -> Vec<(Mm, Mm)> {
        let fixed: f64 = self.widths.iter().sum();
        let mut x = Mm::from(0);
        self.widths
            .iter()
            .map(|w| {
                let width = if *w > 0.0 {
                    Mm::from(*w)
                } else {
                    total - Mm::from(fixed)
                };
                let at = x;
                x += width;
                (at, width)
            })
            .collect()
    }
}
/// Una fila con sus textos ya partidos en líneas, y lo que ocupa.
struct Laid<'a> {
    cells: Vec<(&'a Cell, Style, Vec<String>)>,
    height: Mm,
}
fn lay<'a>(
    row: &'a [Cell],
    columns: &[(Mm, Mm)],
    gap: f64,
    base: Style,
    context: &Context,
) -> Laid<'a> {
    // Las columnas no se tocan: cada texto deja libres dos milímetros.
    let cells: Vec<_> = (row.iter().zip(columns))
        .map(|(c, (_, width))| {
            let style = base.and(c.style);
            let lines = wrap(&c.text, style, *width - Mm::from(2), context);
            (c, style, lines)
        })
        .collect();
    let mut height = Mm::from(0);
    for (_, style, lines) in &cells {
        height = height.max(style.line_height(&context.font_cache) * lines.len() as f64)
    }
    Laid {
        cells,
        height: height + Mm::from(gap * 2.0),
    }
}
impl Laid<'_> {
    /// Se queda con las líneas que caben en `room` y devuelve las demás. Nada, si caben muy pocas.
    fn cut(&mut self, room: Mm, context: &Context) -> Option<Vec<Cell>> {
        let mut rest = vec![];
        for (cell, style, lines) in &mut self.cells {
            let tall = style.line_height(&context.font_cache);
            let fit = (0..lines.len()).take_while(|n| tall * (*n + 1) as f64 <= room);
            let fit = fit.count();
            if fit < 4 && fit < lines.len() {
                return None;
            }
            rest.push(Cell {
                text: lines.split_off(fit).join("\n"),
                style: cell.style,
                right: cell.right,
            })
        }
        Some(rest)
    }
    fn draw(
        &self,
        context: &Context,
        area: &Area<'_>,
        columns: &[(Mm, Mm)],
        top: Mm,
    ) -> Result<(), Error> {
        for ((cell, style, lines), (x, width)) in self.cells.iter().zip(columns) {
            let mut y = top;
            for line in lines.iter().filter(|l| !l.is_empty()) {
                let x = if cell.right {
                    *x + *width - style.str_width(&context.font_cache, line)
                } else {
                    *x
                };
                area.print_str(&context.font_cache, Position::new(x, y), *style, line)?;
                y += style.line_height(&context.font_cache)
            }
        }
        Ok(())
    }
}
fn rule(area: &Area<'_>, y: Mm) {
    let line = vec![Position::new(0, y), Position::new(area.size().width, y)];
    area.draw_line(line, Style::new().with_color(RULE))
}
impl Element for Rows {
    fn render(
        &mut self,
        context: &Context,
        area: Area<'_>,
        style: Style,
    ) -> Result<RenderResult, Error> {
        let columns = self.columns(area.size().width);
        let room = area.size().height;
        let gap = Mm::from(self.gap);
        let laid = |row| lay(row, &columns, self.gap, style, context);
        let mut y = Mm::from(0);
        let head = laid(&self.head);
        let all = self.rows.iter().map(|r| laid(r).height);
        let all = all.fold(head.height, |sum, h| sum + h);
        let mut done = 0;
        let mut rest = None;
        for row in &self.rows {
            let mut row = laid(row);
            let first = done == 0;
            let above = if first { head.height } else { Mm::from(0) };
            let own = above + row.height;
            let need = if first && self.together && all < Mm::from(PAGE) {
                all
            } else {
                own
            };
            if y + need > room {
                if own < Mm::from(PAGE) {
                    break;
                }
                rest = row.cut(room - y - above - gap * 2.0, context);
                if rest.is_none() {
                    break;
                }
                row.height = room - y - above
            }
            if first && !self.head.is_empty() {
                head.draw(context, &area, &columns, y + gap)?;
                y += head.height;
                rule(&area, y)
            }
            row.draw(context, &area, &columns, y + gap)?;
            y += row.height;
            if self.ruled {
                rule(&area, y)
            }
            done += 1;
            if rest.is_some() {
                break;
            }
        }
        self.rows.drain(..done);
        if let Some(rest) = rest {
            self.rows.push_front(rest)
        }
        Ok(RenderResult {
            size: Size::new(area.size().width, y),
            has_more: !self.rows.is_empty(),
        })
    }
}

// ── Página ──

/// Los márgenes de todas las páginas y, abajo, de qué documento son y su número.
pub struct Sheet {
    title: String,
    page: usize,
}
impl Sheet {
    pub fn new(title: String) -> Self {
        Sheet { title, page: 0 }
    }
}
impl PageDecorator for Sheet {
    fn decorate_page<'a>(
        &mut self,
        context: &Context,
        mut area: Area<'a>,
        style: Style,
    ) -> Result<Area<'a>, Error> {
        self.page += 1;
        area.add_margins(Margins::vh(18, 18));
        let style = style.and(soft(8));
        let foot = area.size().height - Mm::from(4);
        rule(&area, foot - Mm::from(2));
        let page = format!("Página {}", self.page);
        let x = area.size().width - style.str_width(&context.font_cache, &page);
        area.print_str(
            &context.font_cache,
            Position::new(0, foot),
            style,
            &self.title,
        )?;
        area.print_str(&context.font_cache, Position::new(x, foot), style, page)?;
        area.set_height(foot - Mm::from(8));
        Ok(area)
    }
}
#[cfg(test)]
mod tests {
    use super::drawn;
    #[test]
    fn lo_pegado_de_word_no_deja_cuadraditos() {
        let has = |c: char| c.is_ascii() || "áéíóúñ•–«»€".contains(c);
        let paint = |t: &str| drawn(t, has);
        assert_eq!(paint("1.\tObjeto"), "1.    Objeto");
        assert_eq!(paint("\u{f0b7} Suelo"), "• Suelo");
        assert_eq!(
            paint("non\u{2011}break 1.200\u{202f}€"),
            "non-break 1.200 €"
        );
        assert_eq!(paint("Listo 👍\u{200b} «sí»\nOtra"), "Listo  «sí»\nOtra");
    }
}
