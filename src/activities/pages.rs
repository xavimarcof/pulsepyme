//! El formulario de una actividad y sus botones de reprogramar y cancelar.
use super::*;
use web::esc;

fn options<T: PartialEq + std::fmt::Display>(values: &[(T, &str)], selected: T) -> String {
    values
        .iter()
        .map(|(value, label)| {
            format!(
                "<option value='{value}'{}>{label}</option>",
                if selected == *value { " selected" } else { "" }
            )
        })
        .collect()
}
pub(crate) fn fields(task: Option<&Task>) -> String {
    let default = Schedule::default();
    let s = task.map(|t| &t.schedule).unwrap_or(&default);
    let types = options(
        &[
            (Kind::FollowUp, Kind::FollowUp.text()),
            (Kind::Call, Kind::Call.text()),
            (Kind::Meeting, Kind::Meeting.text()),
        ],
        s.kind(),
    );
    let alerts = options(
        &[
            (Alert::Auto, "Al inicio o a las 09:00 si no hay hora"),
            (Alert::Min15, "15 minutos antes"),
            (Alert::Min30, "30 minutos antes"),
            (Alert::Hour, "Una hora antes"),
            (Alert::DayBefore, "Día anterior a las 09:00"),
            (Alert::Off, "Sin aviso"),
        ],
        s.alert,
    );
    let used = s.minutes != 0 || !s.place.is_empty() || s.alert != Alert::Auto;
    let rest = format!(
        "<label>Duración en minutos<input name=duracion type=number min=1 max=1440 placeholder='30 con hora' value='{}'></label><label class=wide>Ubicación o enlace<input maxlength=200 name=lugar value='{}'></label><label class=wide>Recordatorio<select name=aviso>{alerts}</select></label><small class=wide>Los avisos llegan a los dispositivos del propietario con notificaciones de tareas activadas.</small>",
        if s.minutes == 0 {
            String::new()
        } else {
            s.minutes.to_string()
        },
        esc(&s.place)
    );
    format!(
        "<label>Tipo<select name=tipo>{types}</select></label><label>Fecha<input type=date name=date value='{}' required></label><label>Hora<input type=time name=hora value='{}'></label><small class=wide>Las llamadas y reuniones requieren hora.</small>{}",
        esc(task.map_or("", |t| &t.date)),
        esc(&s.time),
        ui::more(&rest, used)
    )
}
/// Reprogramar y cancelar, cada cosa para quien puede hacerla.
pub(crate) fn actions(id: u64, i: usize, t: &Task, reschedule: bool, cancel: bool) -> String {
    let key = format!(
        "<input type=hidden name=index value={i}><input type=hidden name=reference value='{}'>",
        esc(&t.uid)
    );
    let title = match (reschedule, cancel) {
        (true, true) => "Reprogramar o cancelar",
        (true, false) => "Reprogramar",
        (false, true) => "Cancelar",
        (false, false) => return String::new(),
    };
    let mut s = format!(
        "<details><summary>{title} · {}</summary>",
        esc(t.schedule.alert_label())
    );
    if reschedule {
        s += &format!(
            "{}{key}<label class=wide>Qué hay que hacer<textarea name=text rows=2 maxlength=1000>{}</textarea></label>{}<button>Guardar cambios</button></form>",
            web::start(id, Op::Reschedule),
            esc(&t.text),
            fields(Some(t))
        )
    }
    if cancel {
        s += &format!(
            "{}{key}<label><input type=checkbox name=status value=confirmar required> Confirmo la cancelación</label><button class=danger>Cancelar actividad</button></form>",
            web::start(id, Op::Cancel)
        )
    }
    s + "</details>"
}
