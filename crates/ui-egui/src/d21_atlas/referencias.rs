//! D21 MONTAJE · LAS REFERENCIAS DE UNA FICHA (copia de las del D21 Lienzo).
//!
//! Al desplegar una ficha se le piden al D21 Launcher sus referencias: lo que subió el equipo en la
//! tarjeta, el ejemplo visual de la IA, lo adjuntado al revisar el arte y el material de la pieza.
//! Cada imagen sale en miniatura; un clic importa al proyecto abierto la imagen, el video o el audio
//! (sin proyecto, o si no es un medio, se abre con su programa de Windows). El launcher baja los
//! archivos a su caché y aquí llega solo la ruta.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use egui::RichText;
use serde_json::{Value, json};

use super::{ROJO, post, recortar, texto};

/// El lado de las miniaturas que se piden (se muestran más chicas; así se ven nítidas).
const LADO_MINI: u64 = 240;
/// El alto con que se muestran en el panel.
const ALTO: f32 = 72.0;

enum Mini {
    Pidiendo,
    Lista(egui::TextureHandle),
    Sin,
}

struct Ref {
    id: String,
    origen: String,
    nombre: String,
    imagen: bool,
}

enum Lista {
    Pidiendo,
    Hecha { refs: Vec<Ref>, drive_fallo: bool },
    Error(String),
}

#[derive(Default)]
struct Estado {
    /// Por ficha (id de la pieza en ATLAS).
    listas: HashMap<String, Lista>,
    /// Por ficha + id de la referencia.
    minis: HashMap<(String, String), Mini>,
    /// Lo que se está bajando entero para abrirlo.
    bajando: HashSet<(String, String)>,
    /// Lo ya bajado que falta abrir o importar.
    por_abrir: Vec<String>,
    aviso: Option<String>,
}

fn estado() -> std::sync::MutexGuard<'static, Estado> {
    static E: OnceLock<Mutex<Estado>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(Estado::default())).lock().unwrap_or_else(|p| p.into_inner())
}

/// El mensaje de error que manda el launcher, o uno general.
fn mensaje(v: &Value, por_defecto: &str) -> String {
    texto(&v["mensaje"]).or_else(|| texto(&v["error"])).unwrap_or_else(|| por_defecto.to_string())
}

fn ref_de(v: &Value) -> Option<Ref> {
    Some(Ref {
        id: texto(&v["id"])?,
        origen: texto(&v["origen"]).unwrap_or_default(),
        nombre: texto(&v["nombre"]).unwrap_or_else(|| "Referencia".into()),
        imagen: v["imagen"].as_bool().unwrap_or(false),
    })
}

fn lista_de(v: &Value) -> Lista {
    Lista::Hecha {
        refs: v["referencias"].as_array().map(|a| a.iter().filter_map(ref_de).collect()).unwrap_or_default(),
        drive_fallo: v["driveFallo"].as_bool().unwrap_or(false),
    }
}

/// Qué es cada origen, en corto, para la etiqueta bajo la miniatura.
fn origen_corto(o: &str) -> &'static str {
    match o {
        "equipo" => "Del equipo",
        "ejemplo" => "Ejemplo IA",
        "revision" => "De la revisión",
        "material" => "Material",
        _ => "Referencia",
    }
}

fn pedir_lista(card: &str, ctx: &egui::Context) {
    estado().listas.insert(card.to_string(), Lista::Pidiendo);
    let (card, ctx) = (card.to_string(), ctx.clone());
    std::thread::spawn(move || {
        let r = match post("/v1/fichas/referencias", &json!({ "card": card })) {
            Ok((200, v)) => lista_de(&v),
            Ok((404, _)) => Lista::Error("Actualiza el D21 Launcher para ver las referencias.".into()),
            Ok((_, v)) => Lista::Error(mensaje(&v, "ATLAS no pudo dar las referencias.")),
            Err(m) => Lista::Error(m),
        };
        estado().listas.insert(card, r);
        ctx.request_repaint();
    });
}

/// Un archivo de la ficha bajado por el launcher: su ruta local.
fn bajar(card: &str, r: (&str, &str), mini: Option<u64>) -> Result<String, String> {
    let (id, nombre) = r;
    let mut cuerpo = json!({ "card": card, "id": id, "nombre": nombre });
    if let Some(m) = mini {
        cuerpo["mini"] = json!(m);
    }
    match post("/v1/fichas/referencias/archivo", &cuerpo)? {
        (200, v) => texto(&v["ruta"]).ok_or_else(|| "Respuesta rara del D21 Launcher.".to_string()),
        (_, v) => Err(mensaje(&v, "No se pudo bajar la referencia.")),
    }
}

/// Decodifica una imagen a la textura de la miniatura.
fn textura(ctx: &egui::Context, nombre: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = filmcraft_media::still::decode_raster(nombre, bytes).ok()?;
    let (w, h) = (img.width as usize, img.height as usize);
    if w == 0 || h == 0 || img.rgba.len() < w * h * 4 {
        return None;
    }
    let color = egui::ColorImage::from_rgba_unmultiplied([w, h], &img.rgba[..w * h * 4]);
    Some(ctx.load_texture(format!("d21-ref-{nombre}"), color, egui::TextureOptions::LINEAR))
}

fn pedir_mini(card: &str, r: &Ref, ctx: &egui::Context) {
    let clave = (card.to_string(), r.id.clone());
    estado().minis.insert(clave.clone(), Mini::Pidiendo);
    let (card, id, nombre, ctx) = (card.to_string(), r.id.clone(), r.nombre.clone(), ctx.clone());
    std::thread::spawn(move || {
        let tex = bajar(&card, (&id, &nombre), Some(LADO_MINI))
            .ok()
            .and_then(|ruta| std::fs::read(ruta).ok())
            .and_then(|b| textura(&ctx, &format!("{card}-{id}"), &b));
        estado().minis.insert(clave, tex.map_or(Mini::Sin, Mini::Lista));
        ctx.request_repaint();
    });
}

fn pedir_entera(card: &str, r: &Ref, ctx: &egui::Context) {
    let clave = (card.to_string(), r.id.clone());
    {
        let mut e = estado();
        if !e.bajando.insert(clave.clone()) {
            return;
        }
        e.aviso = None;
    }
    let (card, id, nombre, ctx) = (card.to_string(), r.id.clone(), r.nombre.clone(), ctx.clone());
    std::thread::spawn(move || {
        let r = bajar(&card, (&id, &nombre), None);
        let mut e = estado();
        e.bajando.remove(&clave);
        match r {
            Ok(ruta) => e.por_abrir.push(ruta),
            Err(m) => e.aviso = Some(format!("No pude abrir «{nombre}»: {m}")),
        }
        drop(e);
        ctx.request_repaint();
    });
}

/// Lo que ya se bajó y hay que abrir o importar. El panel lo hace fuera de su candado.
pub(super) fn por_abrir() -> Vec<String> {
    std::mem::take(&mut estado().por_abrir)
}

/// Abre con su programa de Windows lo que no entra al proyecto (un PDF, o todo si no hay proyecto).
#[cfg(windows)]
pub(super) fn abrir_fuera(ruta: &str) {
    let _ = std::process::Command::new("explorer").arg(ruta).spawn();
}

#[cfg(not(windows))]
pub(super) fn abrir_fuera(_ruta: &str) {}

/// La sección «Referencias» de una ficha desplegada.
pub(super) fn seccion(ui: &mut egui::Ui, ctx: &egui::Context, card: &str) {
    let pedir = !estado().listas.contains_key(card);
    if pedir {
        pedir_lista(card, ctx);
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Referencias").small().strong());
        let pidiendo = matches!(estado().listas.get(card), Some(Lista::Pidiendo));
        if pidiendo {
            ui.spinner();
        } else if ui.small_button("↻").on_hover_text("Volver a pedirlas a ATLAS").clicked() {
            let mut e = estado();
            e.listas.remove(card);
            e.minis.retain(|(c, _), _| c != card);
        }
    });

    // Lo que hace falta pedir se decide con el candado y se pide sin él.
    let mut faltan: Vec<Ref> = vec![];
    let mut abrir: Option<Ref> = None;
    {
        let e = estado();
        match e.listas.get(card) {
            None | Some(Lista::Pidiendo) => {}
            Some(Lista::Error(m)) => {
                ui.add(egui::Label::new(RichText::new(m.as_str()).small().color(ROJO)).wrap());
            }
            Some(Lista::Hecha { refs, drive_fallo }) => {
                if refs.is_empty() {
                    ui.label(RichText::new("Esta ficha no tiene referencias subidas en ATLAS. Las que estén como enlace van en el brief.").small().weak());
                }
                if *drive_fallo {
                    ui.label(RichText::new("Drive no respondió: puede faltar material.").small().color(ROJO));
                }
                ui.horizontal_wrapped(|ui| {
                    for r in refs {
                        let clave = (card.to_string(), r.id.clone());
                        let bajando = e.bajando.contains(&clave);
                        let resp = ui
                            .vertical(|ui| {
                                ui.set_max_width(ALTO * 1.4);
                                let boton = match (r.imagen, e.minis.get(&clave)) {
                                    (true, Some(Mini::Lista(tex))) => {
                                        let [w, h] = tex.size();
                                        let ancho = (ALTO * w as f32 / h.max(1) as f32).clamp(ALTO * 0.5, ALTO * 1.4);
                                        let tam = egui::vec2(ancho, ALTO);
                                        ui.add(
                                            egui::Image::new(egui::load::SizedTexture::new(tex.id(), tam))
                                                .fit_to_exact_size(tam)
                                                .sense(egui::Sense::click()),
                                        )
                                    }
                                    (true, Some(Mini::Pidiendo)) => {
                                        ui.add_sized([ALTO, ALTO], egui::Spinner::new())
                                    }
                                    (true, None) => {
                                        faltan.push(Ref { id: r.id.clone(), origen: r.origen.clone(), nombre: r.nombre.clone(), imagen: true });
                                        ui.add_sized([ALTO, ALTO], egui::Spinner::new())
                                    }
                                    _ => ui.add_sized([ALTO, ALTO], egui::Button::new(RichText::new(icono(&r.nombre)).size(22.0))),
                                };
                                ui.label(RichText::new(if bajando { "Abriendo…".into() } else { origen_corto(&r.origen).to_string() }).small().weak());
                                boton
                            })
                            .inner;
                        let resp = resp.on_hover_text(format!("{}\nClic: {}", recortar(&r.nombre, 80), if super::es_medio(&extension(&r.nombre)) { "importarlo al proyecto" } else { "abrirlo con su programa" }));
                        if resp.clicked() && !bajando {
                            abrir = Some(Ref { id: r.id.clone(), origen: r.origen.clone(), nombre: r.nombre.clone(), imagen: r.imagen });
                        }
                    }
                });
            }
        }
        if let Some(a) = &e.aviso {
            ui.add(egui::Label::new(RichText::new(a.as_str()).small().color(ROJO)).wrap());
        }
    }
    for r in faltan {
        pedir_mini(card, &r, ctx);
    }
    if let Some(r) = abrir {
        pedir_entera(card, &r, ctx);
    }
    ui.add_space(3.0);
}

fn extension(nombre: &str) -> String {
    std::path::Path::new(nombre).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// Un símbolo para lo que no tiene miniatura.
fn icono(nombre: &str) -> &'static str {
    let n = nombre.to_ascii_lowercase();
    if [".mp4", ".mov", ".avi", ".mkv", ".webm"].iter().any(|e| n.ends_with(e)) {
        "▶"
    } else if n.ends_with(".pdf") {
        "PDF"
    } else {
        "📄"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d21_referencias_desde_el_json_del_launcher() {
        let v: Value = serde_json::from_str(
            r#"{"referencias":[
              {"id":"e:abc-1.png","origen":"equipo","nombre":"goma.png","mime":"image/png","imagen":true,"tamano":10},
              {"id":"m:driveMat1aaaa","origen":"material","nombre":"camion.mp4","mime":"video/mp4","imagen":false},
              {"origen":"sin id"}],
              "driveFallo":true}"#,
        )
        .unwrap();
        let Lista::Hecha { refs, drive_fallo } = lista_de(&v) else { panic!("debía ser una lista") };
        assert!(drive_fallo);
        assert_eq!(refs.len(), 2, "la que no trae id se descarta");
        assert!(refs[0].imagen && !refs[1].imagen);
        assert_eq!(origen_corto(&refs[1].origen), "Material");
        assert_eq!(icono(&refs[1].nombre), "▶");
        assert_eq!(icono("brief.PDF"), "PDF");
    }

    #[test]
    fn d21_mensaje_del_launcher() {
        assert_eq!(mensaje(&json!({ "error": "x", "mensaje": "Sin conexión con ATLAS." }), "otro"), "Sin conexión con ATLAS.");
        assert_eq!(mensaje(&json!({}), "otro"), "otro");
    }
}
