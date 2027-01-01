//! Las entregas del mes, en calendario o en cronograma.
use super::{board::View, *};
use chrono::{Datelike, Days, Months};

/// El mes que se enseña.
struct Month {
    first: NaiveDate,
    last: NaiveDate,
}
impl Month {
    fn of(view: &View, today: NaiveDate) -> Answer<Self> {
        let first = if view.month.is_empty() {
            today.with_day(1).ok_or(BAD)?
        } else {
            NaiveDate::parse_from_str(&format!("{}-01", view.month), "%F").map_err(|_| BAD)?
        };
        if !(1900..=2200).contains(&first.year()) {
            return Err(BAD);
        }
        let last = first
            .checked_add_months(Months::new(1))
            .and_then(|next| next.checked_sub_days(Days::new(1)))
            .ok_or(BAD)?;
        Ok(Month { first, last })
    }
    fn days(&self) -> u32 {
        self.last.day()
    }
    /// Título del mes, con los enlaces al anterior y al siguiente.
    fn heading(&self, view: &View) -> Answer<String> {
        const NAMES: [&str; 12] = [
            "Enero",
            "Febrero",
            "Marzo",
            "Abril",
            "Mayo",
            "Junio",
            "Julio",
            "Agosto",
            "Septiembre",
            "Octubre",
            "Noviembre",
            "Diciembre",
        ];
        let around = |d: Option<NaiveDate>| Ok::<_, StatusCode>(d.ok_or(BAD)?.format("%Y-%m"));
        let keep = view.keep();
        Ok(format!(
            "<div class=kmonth><a href='{BASE}?view={}{keep}&amp;month={}' aria-label='Mes anterior'>{}</a><b>{} {}</b><a href='{BASE}?view={}{keep}&amp;month={}' aria-label='Mes siguiente'>{}</a></div>",
            view.view,
            around(self.first.checked_sub_days(Days::new(1)))?,
            ui::icon("chevron-left"),
            NAMES[self.first.month0() as usize],
            self.first.year(),
            view.view,
            around(self.last.checked_add_days(Days::new(1)))?,
            ui::icon("chevron-right")
        ))
    }
}
pub(super) fn calendar(rows: &[&Item], view: &View, today: NaiveDate) -> Answer<String> {
    let month = Month::of(view, today)?;
    let mut h = month.heading(view)?;
    h += &if view.view == "gantt" {
        gantt(rows, &month, today)
    } else {
        grid(rows, &month, today)
    };
    let (first, last) = (month.first.to_string(), month.last.to_string());
    let scheduled = rows
        .iter()
        .filter(|r| !r.p.due.is_empty() && r.p.due >= first && r.p.due <= last)
        .count();
    Ok(h + &format!(
        "<p>{} este mes · {}</p>",
        import::wizard::plural(scheduled, "entrega", "entregas"),
        import::wizard::plural(
            rows.iter().filter(|r| r.p.due.is_empty()).count(),
            "proyecto sin fecha",
            "proyectos sin fecha"
        )
    ))
}
/// Una fila por proyecto, del inicio a la entrega.
fn gantt(rows: &[&Item], month: &Month, today: NaiveDate) -> String {
    let (first, last, n) = (month.first, month.last, month.days());
    let grid = format!("style='grid-template-columns:repeat({n},minmax(0,1fr))'");
    let mut scale = String::new();
    for d in (1..=n).step_by(7) {
        scale += &format!("<small style='grid-column:{d} / span 3'>{d}</small>")
    }
    let now = if today >= first && today <= last {
        format!("<u style='grid-column:{}' title='Hoy'></u>", today.day())
    } else {
        String::new()
    };
    let mut h = format!(
        "<div class=kgantt><div><span><small>Proyecto</small></span><div class='kdays kscale' {grid}>{scale}</div></div>"
    );
    for r in rows {
        let Ok(due) = NaiveDate::parse_from_str(&r.p.due, "%F") else {
            continue;
        };
        let start = NaiveDate::parse_from_str(&r.p.start, "%F").unwrap_or(due);
        if due < first || start > last {
            continue;
        }
        h += &format!(
            "<a href='{BASE}?open={}'><span><b>{}</b><small>{} – {}</small></span><div class=kdays {grid}>{now}<i class='{}' style='grid-column:{} / {}'></i></div></a>",
            esc(r.key),
            esc(r.title),
            dates::short(start),
            dates::short(due),
            if r.p.phase == 3 {
                "kdone"
            } else if due < today {
                "klate"
            } else {
                ""
            },
            start.max(first).day(),
            due.min(last).day() + 1
        );
    }
    h + "</div><small>Sin inicio indicado, se representa solo el día de entrega.</small>"
}
/// Un cuadro por día, con las entregas de ese día.
fn grid(rows: &[&Item], month: &Month, today: NaiveDate) -> String {
    let mut h = String::from("<div class=kcalendar>");
    for day in ["Lu", "Ma", "Mi", "Ju", "Vi", "Sá", "Do"] {
        h += &format!("<b>{day}</b>")
    }
    // Los días de los meses vecinos, en blanco: sin ellos el mes quedaba sin sus líneas.
    let blank = "<div class=kblank aria-hidden=true></div>";
    h += &blank.repeat(month.first.weekday().num_days_from_monday() as usize);
    for d in month.first.iter_days().take(month.days() as usize) {
        let (i, date) = (d.day(), d.to_string());
        let entries: String = rows
            .iter()
            .filter(|r| r.p.due == date)
            .map(|r| format!("<a href='{BASE}?open={}'>{}</a>", esc(r.key), esc(r.title)))
            .collect();
        h += &format!(
            "<div class='{} {}' style='grid-column:{}'><small>{i}</small>{entries}</div>",
            if d == today { "ktoday" } else { "" },
            if entries.is_empty() { "kblank" } else { "" },
            d.weekday().number_from_monday()
        )
    }
    h + &blank.repeat(6 - month.last.weekday().num_days_from_monday() as usize) + "</div>"
}
