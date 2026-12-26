//! Pasos 5 y 6 del asistente: cómo se usa el buzón dentro del CRM y el resumen final.
use super::*;
/// Selector de color, con la opción de dejar el automático.
pub fn color_field(c: &str) -> String {
    format!(
        "<div class=wfield><span>Color del buzón</span><span class=wcolor><label class=wide><input type=checkbox name=color_propio value=1{}> Elegir</label><input type=color name=color value='{}' aria-label='Color del buzón'></span></div>",
        if c.is_empty() { "" } else { " checked" },
        if c.is_empty() { "#0b614e" } else { c }
    )
}
/// Lo que supone elegir «Solo manual».
const HAND: &str = "Con «Solo manual», el correo entra cuando alguien pulsa «Sincronizar ahora». Hasta entonces no verás las respuestas ni sabrás si un correo tuyo ha rebotado.";
/// Campos de sincronización y contenido, compartidos con la configuración de la cuenta.
pub fn sync_fields(c: &Choice, known: &[Folder], pop3: bool, done: bool) -> String {
    let every: String = std::iter::once((0u16, "Solo manual"))
        .chain(sync::INTERVALS.into_iter().filter(|(m, _)| *m > 0))
        .map(|(m, l)| {
            format!(
                "<option value={m}{}>{l}</option>",
                if c.every == m { " selected" } else { "" }
            )
        })
        .collect();
    let window: String = sync::WINDOWS
        .iter()
        .map(|(d, l)| {
            format!(
                "<option value={d}{}>{l}</option>",
                if c.window == *d { " selected" } else { "" }
            )
        })
        .collect();
    let dirs: String = known
        .iter()
        .map(|f| {
            format!(
                "<label class=wide><input type=checkbox name=carpeta value='{}'{}> {} {}</label>",
                esc(&f.path),
                if c.folders.is_empty() || c.folders.contains(&f.path) {
                    " checked"
                } else {
                    ""
                },
                esc(&f.name),
                if f.count > 0 {
                    format!("<small>{}</small>", count(f.count as usize, "mensaje"))
                } else {
                    String::new()
                }
            )
        })
        .collect();
    format!(
        "<fieldset><legend>Sincronización</legend><div class=wgrid><label>Frecuencia<select name=cada>{every}</select></label>{}</div><p class='mhint whand'>{HAND}</p>{}{}</fieldset>\
         {}\
         <fieldset><legend>Adjuntos</legend><label>Descarga{}</label></fieldset>\
         <details class=wadv><summary>Ritmo y límites de la descarga</summary><div class='wgrid three'><label>Mensajes por lote<input name=lote inputmode=numeric maxlength=3 value='{}' placeholder='Automático'></label><label>Segundos entre lotes<input name=espera inputmode=numeric maxlength=3 value='{}' placeholder='Automático'></label><label>Tope de mensajes<input name=tope inputmode=numeric maxlength=6 value='{}' placeholder='Sin tope'></label></div><p class=mhint>Lotes pequeños y con pausas evitan que el proveedor limite la cuenta. El tope solo afecta a la primera descarga: al llegar a él se da por terminada y desde entonces entra lo nuevo.</p></details>",
        // Terminada la primera descarga ya no se cambia: se enseña, sin poder tocarla.
        format!(
            "<label>Primera descarga<select name=ventana{}>{window}</select></label>",
            if done { " disabled" } else { "" }
        ),
        if done {
            String::new()
        } else {
            "<label class=wide data-all><input type=checkbox name=todo_ok value=1> Confirmo que quiero traer todo el historial (solo si eliges «Todo el buzón»)</label>".into()
        },
        if pop3 {
            "<p class=mhint>Con POP3 solo llega la bandeja de entrada.</p>"
        } else {
            ""
        },
        if dirs.is_empty() || pop3 {
            String::new()
        } else {
            format!(
                "<details class=wadv><summary>Carpetas que se sincronizan</summary><input type=hidden name=carpetas value=1><div class=wlist>{dirs}</div></details>"
            )
        },
        pick(
            "archivos",
            c.files.text(),
            &[
                (Download::OnOpen.text(), "Al abrirlos (recomendado)"),
                (
                    Download::Auto.text(),
                    "Automática, para los mensajes recientes"
                ),
                (Download::Never.text(), "Nunca guardar copias en el CRM"),
            ]
        ),
        if c.lot > 0 {
            c.lot.to_string()
        } else {
            String::new()
        },
        if c.gap > 0 {
            c.gap.to_string()
        } else {
            String::new()
        },
        if c.cap > 0 {
            c.cap.to_string()
        } else {
            String::new()
        },
    )
}
/// Lo que falta por elegir en este paso.
pub(super) struct Missing {
    pub(super) gap: Gap,
    pub(super) text: String,
    /// Ya se había marcado «Compartido».
    pub(super) shared: bool,
}
pub(super) fn personal_page(
    draft: &str,
    v: &Value,
    c: &Choice,
    notice: &str,
    missing: Option<&Missing>,
) -> Html<String> {
    // Se dice donde se arregla y no arriba, que en el móvil queda a dos pantallas; el navegador lleva hasta ahí.
    let note = |at: Gap| {
        missing.filter(|m| m.gap == at).map_or(String::new(), |m| {
            format!(
                "<p class='mnote warn wmiss' role=alert tabindex=-1 autofocus>{}{}</p>",
                ui::icon("circle-alert"),
                esc(&m.text)
            )
        })
    };
    let lacks = |at: Gap| missing.is_some_and(|m| m.gap == at);
    let live = org::live();
    let users = setup::active(&live);
    let owners = setup::owner_options(&users, &c.owner);
    let people = setup::people_boxes(&users, &c.users);
    let groups = setup::group_boxes(&live, &c.groups);
    let known = known_folders(&v["folders"]);
    let pop3 = v["in"]["proto"] == "pop3";
    let shared = !c.personal
        && (c.everyone
            || !c.users.is_empty()
            || !c.groups.is_empty()
            || missing.is_some_and(|m| m.shared));
    let body = format!(
        "<article class=card>{FORM}<input type=hidden name=op value={}><input type=hidden name=a value='{}'>\
         <fieldset><legend>Remitente</legend><div class=wgrid><label>Nombre visible al enviar<input name=nombre maxlength=80 value='{}' placeholder='Ej.: Tu Empresa · Ventas'></label>\
         {}</div>\
         <label>Firma<textarea name=firma rows=3 maxlength=2000 placeholder='Nombre, cargo y teléfono'>{}</textarea></label>\
         {}<label class=wide><input type=checkbox name=predeterminada value=1{}> Usar esta cuenta por defecto al escribir</label></fieldset>\
         <fieldset><legend>Quién usa este buzón</legend>{}<label class=wide><input type=radio name=tipo value=personal required{}> <span><b>Personal</b> Solo lo ve su titular. Ni siquiera quien administra el CRM puede leerlo.</span></label>\
         <div data-for=personal>{}<label>Titular<select name=titular><option value=''>Elegir…</option>{owners}</select></label></div>\
         <label class=wide><input type=radio name=tipo value=compartido{}> <span><b>Compartido</b> Lo ven las personas y equipos que elijas, si su rol incluye la bandeja.</span></label>\
         <div data-for=compartido><label class=wide><input type=checkbox name=todos value=1{}> Todas las personas cuyo rol incluya la bandeja de correo</label>{}<details{}><summary>Solo algunas personas o equipos</summary><div class=wlist>{people}{groups}</div></details></div></fieldset>\
         {}{}\
         <label class=wide><input type=checkbox name=empezar value=1{}> Empezar a descargar al terminar y continuar en segundo plano</label>\
         <div class=wacts><a class=btn href='{URL}?paso=4&a={}'>Atrás</a><button class=primary>Continuar</button></div></form></article>",
        WizardOp::Choose,
        esc(draft),
        esc(&c.name),
        color_field(&c.color),
        esc(&c.signature),
        if v["out"].is_null() {
            String::new()
        } else {
            format!(
                "{}<details class=wadv{}><summary>Alias desde los que también puede escribir</summary><label>Una dirección por línea<textarea name=alias rows=2 maxlength=2000 autocapitalize=none>{}</textarea></label><p class=mhint>Tienen que estar autorizados en tu proveedor. Si no lo están, rechazará el envío.</p></details>",
                note(Gap::Aliases),
                if c.aliases.is_empty() { "" } else { " open" },
                esc(&c.aliases.join("\n"))
            )
        },
        checked(c.first),
        note(Gap::Kind),
        checked(c.personal),
        note(Gap::Owner),
        checked(shared),
        checked(c.everyone),
        note(Gap::People),
        if c.users.is_empty() && c.groups.is_empty() && !lacks(Gap::People) {
            ""
        } else {
            " open"
        },
        note(Gap::Sync),
        sync_fields(c, &known, pop3, false),
        checked(c.start),
        esc(draft),
    );
    wizard(
        5,
        "Personaliza el buzón",
        "Todo esto se puede cambiar después en Ajustes → Correo.",
        notice,
        &body,
    )
}

// ── Paso 6: resumen ──
fn access_text(c: &Choice) -> String {
    let live = org::live();
    if c.personal {
        return format!("Personal de {}", esc(&org::name_of(&c.owner)));
    }
    if c.everyone {
        return "Compartido con todas las personas con permiso de bandeja".into();
    }
    let mut who: Vec<String> = c.users.iter().map(|u| esc(&org::name_of(u))).collect();
    who.extend(
        c.groups
            .iter()
            .filter_map(|g| live.org.group(*g).map(|g| esc(&g.name))),
    );
    format!("Compartido con {}", who.join(", "))
}
pub(super) fn summary(draft: &str, v: &Value, c: &Choice, notice: &str) -> Html<String> {
    let label = |list: &[(u16, &'static str)], n: u16| {
        list.iter().find(|(k, _)| *k == n).map_or("Manual", |p| p.1)
    };
    let known = known_folders(&v["folders"]);
    let list = v["checks"].as_array().cloned().unwrap_or_default();
    let logo =
        catalog::mail(v["brand"].as_str().unwrap_or_default()).map_or("imap", |p| p.logo.as_str());
    let body = format!(
        "<article class=card><div class=wwho>{}<b>{}</b></div>{}<dl class=kv><dt>Nombre visible<dd>{}<dt>Quién lo usa<dd>{}<dt>Sincronización<dd>{}<dt>Primera descarga<dd>{}{}<dt>Carpetas<dd>{}<dt>Adjuntos<dd>{}<dt>Alias<dd>{}<dt>Inteligencia artificial<dd>Desactivada para este buzón</dl>{}\
         {FORM}<input type=hidden name=op value={}><input type=hidden name=a value='{}'><div class=wacts><a class=btn href='{URL}?paso=5&a={}'>Atrás</a><button class=primary data-busy='Conectando…'>{}Conectar el buzón</button></div></form></article>",
        brand::logo(logo, 28),
        esc(v["address"].as_str().unwrap_or_default()),
        conn(v),
        if c.name.is_empty() {
            "El de cada persona que escribe".into()
        } else {
            esc(&c.name)
        },
        access_text(c),
        if c.every == 0 {
            "Solo manual: las respuestas y los rebotes no se ven hasta que alguien sincroniza"
        } else {
            label(&sync::INTERVALS, c.every)
        },
        label(&sync::WINDOWS, c.window),
        if c.cap > 0 {
            format!(", hasta {}", count(c.cap as usize, "mensaje"))
        } else {
            String::new()
        },
        if v["in"]["proto"] == "pop3" {
            "Bandeja de entrada".into()
        } else if c.folders.is_empty() {
            "Todas".into()
        } else {
            known
                .iter()
                .filter(|k| c.folders.contains(&k.path))
                .map(|k| esc(&k.name))
                .collect::<Vec<_>>()
                .join(", ")
        },
        match c.files {
            Download::Auto => "Se descargan solos los de mensajes recientes",
            Download::Never => "No se guardan copias en el CRM",
            Download::OnOpen | Download::Other(_) => "Se descargan al abrirlos",
        },
        if c.aliases.is_empty() {
            "Ninguno".into()
        } else {
            esc(&c.aliases.join(", "))
        },
        if !v["out"].is_null() && state_of(&list, "out_auth") != "ok" {
            format!(
                "<p class='mnote warn'>{}El envío no se ha podido comprobar: podrás recibir, pero revisa la salida antes de escribir desde este buzón.</p>",
                ui::icon("triangle-alert")
            )
        } else {
            String::new()
        },
        WizardOp::Connect,
        esc(draft),
        esc(draft),
        ui::icon("plug"),
    );
    let body = if c.personal && setup::blind(&c.owner) {
        format!("{}{body}", setup::blind_note(&c.owner))
    } else {
        body
    };
    wizard(
        6,
        "Revisa y conecta",
        "No se ha guardado nada todavía.",
        notice,
        &body,
    )
}
