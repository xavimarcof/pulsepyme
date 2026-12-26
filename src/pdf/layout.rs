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
/// Parte un texto en líneas que caben a lo ancho. Una palabra que no cabe entera se corta.
fn wrap(text: &str, style: Style, width: Mm, context: &Context) -> Vec<String> {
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
/// cabecera.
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
/// Más alto que esto no cabe ni en una página vacía: se pinta hasta donde llegue.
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
        for row in &self.rows {
            let row = laid(row);
            let first = done == 0;
            let need = match (first, self.together) {
                (true, true) => all,
                (true, false) => head.height + row.height,
                _ => row.height,
            };
            if y + need > room && need < Mm::from(PAGE) {
                break;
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
            done += 1
        }
        self.rows.drain(..done);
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
