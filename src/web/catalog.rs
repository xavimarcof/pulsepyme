//! El catálogo de productos y servicios, o solo las tarifas para quien no lo gestiona.
use super::*;
use perms::{A, M};

pub async fn catalog(State(db): State<Db>) -> Result<Html<String>, StatusCode> {
    let products = sales::catalog(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if !team::can(M::Catalogo, A::Ver) {
        return Ok(Html(page(&rates(&products))));
    }
    let frozen = team::preview();
    let mut s = ui::header(
        "Comercial",
        "Catálogo",
        "Productos y servicios con su tarifa. Los cambios solo afectan a las líneas que añadas a partir de ahora.",
        &import::links("productos", "productos"),
    ) + &format!(
        "<div class=grid><article><h2>Tarifas</h2>{}",
        if products.is_empty() {
            ui::empty(
                "package",
                "Catálogo vacío",
                "Añade tu primer producto o servicio para usarlo en los presupuestos.",
                "",
            )
        } else {
            String::new()
        }
    );
    for p in &products {
        s += &row(p, frozen)
    }
    s += "</article>";
    if team::can(M::Catalogo, A::Crear) && !frozen {
        s += &format!(
            "<article><h2>Nuevo producto o servicio</h2>{}</article>",
            product_form((0, ""), "", "", "21", [""; 3])
        );
    }
    Ok(Html(page(&(s + "</div>"))))
}
/// Precios vigentes, sin nada que gestionar.
fn rates(products: &[sales::Product]) -> String {
    let mut s = ui::header(
        "Comercial",
        "Tarifas",
        "Precios vigentes para preparar presupuestos.",
        "",
    ) + "<article>";
    for p in products.iter().filter(|p| p.active) {
        s += &format!(
            "<div class=row><b>{}</b>{}</div>",
            esc(&p.name),
            web::kept(format!("{} + {} % IVA", money(p.unit), p.rate))
        );
    }
    s + "</article>"
}
/// Un producto, con el botón para archivarlo o recuperarlo y el formulario para editarlo.
fn row(p: &sales::Product, frozen: bool) -> String {
    let mut s = format!(
        "<div class=row><div><b>{}</b><small>{}{}</small></div>{}{}</div>",
        esc(&p.name),
        web::kept(format!("{} + {} % IVA", money(p.unit), p.rate)),
        [p.reference.as_str(), p.category.as_str()]
            .iter()
            .filter(|v| !v.is_empty())
            .map(|v| format!(" · {}", esc(v)))
            .collect::<String>(),
        if p.active {
            String::new()
        } else {
            ui::badge("", "Archivado")
        },
        if !p.active && team::can(M::Catalogo, A::Restaurar) && !frozen {
            format!(
                "{}<button class=sm name=product value={}>Reactivar</button></form>",
                start(0, Op::Activate),
                p.id
            )
        } else {
            String::new()
        }
    );
    if p.active && team::can(M::Catalogo, A::Editar) && !frozen {
        s += &format!(
            "<details><summary>Editar tarifa</summary>{}</details>",
            product_form(
                (p.id, &sales::product_print(p)),
                &p.name,
                &dashboard::facturas::decimal(p.unit),
                &p.rate.to_string(),
                [&p.reference, &p.category, &p.detail]
            )
        )
    }
    if p.active && team::can(M::Catalogo, A::Archivar) && !frozen {
        s += &format!(
            "<details><summary>Archivar</summary><p>Deja de ofrecerse en los presupuestos nuevos. Los que ya lo tienen no cambian, y se puede reactivar.</p>{}<label class=wide><input type=checkbox required> Confirmo el archivado</label><button class=danger name=product value={}>Archivar</button></form></details>",
            start(0, Op::Activate),
            p.id
        )
    }
    s
}
/// `seen`: la huella de la tarifa que se cambia.
fn product_form(
    (id, seen): (u64, &str),
    name: &str,
    price: &str,
    rate: &str,
    extra: [&str; 3],
) -> String {
    let used = extra.iter().any(|v| !v.is_empty());
    let [reference, category, detail] = extra;
    let rest = format!(
        "<label>Referencia<input name=reference value='{}' maxlength=60></label><label>Categoría<input name=category value='{}' maxlength=60></label><label class=wide>Descripción<textarea name=detail rows=2 maxlength=1000>{}</textarea></label>",
        esc(reference),
        esc(category),
        esc(detail)
    );
    format!(
        "{}<input type=hidden name=product value={id}><input type=hidden name=seen value='{seen}'><label>Nombre<input name=text value='{}' required maxlength=160></label><label>Precio sin IVA (€)<input name=price inputmode=decimal value='{price}' required></label><label>IVA (%)<input type=number name=rate min=0 max=100 value='{rate}' required></label>{}<button>Guardar</button></form>",
        start(0, Op::Product),
        esc(name),
        ui::more(&rest, used)
    )
}
