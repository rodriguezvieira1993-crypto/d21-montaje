//! D21 Montaje: nada de comunicación ni información externa que no sea de D21 (la misma regla del
//! D21 Lienzo, pedido de Alejandro del 2026-12-07). Fuera: el buscador de actualizaciones de
//! FilmCraft (las versiones llegan por el D21 Launcher) y los enlaces a Discord, a los sitios de
//! FilmCraft y ArtCraft, a su ayuda en GitHub y a «Informar de un problema». Se quitan del menú
//! Ayuda, de la cabecera (botón Discord), de la pantalla de inicio y de «Acerca de», y
//! `links::open` se niega a abrirlos por cualquier otro camino. ATLAS y las carpetas del cliente
//! siguen abriéndose.
//!
//! Lo que FilmCraft baja para funcionar (las voces naturales, el diccionario de pronunciación, los
//! modelos de transcripción) se queda: son parte del programa, no enlaces ni noticias, y solo se
//! bajan la primera vez que se usan.
//!
//! Cada gancho en el código de upstream es una sola línea que llama aquí. En las pruebas de upstream
//! (`cfg(test)`) los ganchos dejan pasar todo, para que esas pruebas sigan midiendo lo de upstream;
//! las pruebas `d21_` de este archivo miden las reglas por su lado.

use craft::menu::Row;
use craft::ui::patterns::form_dialogs::AboutInfo;

/// Los ganchos actúan en el programa, no en las pruebas de upstream.
pub(crate) const ACTIVO: bool = !cfg!(test);

/// El buscador de actualizaciones de upstream, apagado: el Montaje se actualiza por el D21 Launcher.
pub(crate) const SIN_ACTUALIZADOR: bool = ACTIVO;

/// Comandos del menú Ayuda que llevan fuera de D21.
const COMANDOS_EXTERNOS: &[&str] =
    &["help.discord", "help.website", "help.appPage", "help.github", "help.reportIssue", "help.filmcraftHelp", "app.checkForUpdates"];

/// Destinos de upstream que el Montaje no abre.
const DESTINOS_EXTERNOS: &[&str] = &["https://getartcraft.com", "https://discord.gg/", "https://github.com/storytold/"];

pub(crate) const NO_DISPONIBLE: &str = "Esta opción no está disponible en D21 Montaje.";

fn comando_externo(id: &str) -> bool {
    COMANDOS_EXTERNOS.contains(&id)
}

fn url_externa(url: &str) -> bool {
    let url = url.trim().to_ascii_lowercase();
    DESTINOS_EXTERNOS.iter().any(|d| url.starts_with(d))
}

/// Gancho de `menus::route` (por `d21_atlas::comando`): el comando no corre.
pub(crate) fn bloquea_comando(id: &str) -> bool {
    ACTIVO && comando_externo(id)
}

/// Gancho de `links::open`: el enlace no se abre y la barra de estado lo dice.
pub(crate) fn bloquear(app: &mut crate::FilmcraftApp, url: &str) -> bool {
    let si = ACTIVO && url_externa(url);
    if si {
        app.ui.status = NO_DISPONIBLE.to_string();
    }
    si
}

/// Gancho de `menu_model::rows`: sin las filas externas y con el menú ATLAS.
pub(crate) fn quitar_del_menu(rows: &mut Vec<Row>) {
    if ACTIVO {
        filtrar_filas(rows);
    }
}

/// Quita las filas externas y los separadores que queden sobrando en su menú (al principio, al
/// final o dos seguidos).
fn filtrar_filas(rows: &mut Vec<Row>) {
    rows.retain(|r| !comando_externo(&r.command.id));
    let menu = |r: &Row| r.path.first().cloned();
    let separador = |r: &Row| r.label == "---";
    let mut quedan: Vec<Row> = Vec::with_capacity(rows.len());
    for r in rows.drain(..) {
        if separador(&r) {
            let tras_otro = quedan.last().is_none_or(|p| menu(p) != menu(&r) || separador(p));
            if tras_otro {
                continue;
            }
        }
        quedan.push(r);
    }
    let mut i = 0;
    while i < quedan.len() {
        let ultimo_del_menu = quedan.get(i + 1).is_none_or(|s| menu(s) != menu(&quedan[i]));
        if separador(&quedan[i]) && ultimo_del_menu {
            quedan.remove(i);
        } else {
            i += 1;
        }
    }
    *rows = quedan;
}

/// Gancho de la cabecera: el botón Discord se ve solo en las pruebas de upstream.
pub(crate) fn muestra_discord() -> bool {
    !ACTIVO
}

/// Gancho del pie de Inicio: cuántos enlaces de la comunidad se muestran (ninguno en el Montaje).
pub(crate) fn enlaces_de_inicio(upstream: usize) -> usize {
    if ACTIVO { 0 } else { upstream }
}

/// Gancho de «Acerca de»: sin botón de Discord ni enlaces de upstream.
pub(crate) fn acerca(info: AboutInfo) -> AboutInfo {
    if ACTIVO { acerca_sin_externos(info) } else { info }
}

fn acerca_sin_externos(mut info: AboutInfo) -> AboutInfo {
    if info.community.as_ref().is_some_and(|c| url_externa(&c.url)) {
        info.community = None;
    }
    info.links.retain(|l| !url_externa(&l.url));
    info
}

/// Gancho de `os_window::name_for`: el nombre que se ve (título, Acerca de). En las pruebas de
/// upstream sigue siendo «FilmCraft».
pub(crate) const fn nombre(upstream: &'static str) -> &'static str {
    if ACTIVO { "D21 Montaje" } else { upstream }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fila(menu: &str, id: &str) -> Row {
        Row::new(&[menu], id, id)
    }

    #[test]
    fn d21_ayuda_queda_sin_enlaces_externos_ni_separadores_sueltos() {
        let mut rows = vec![
            fila("Window", "window.workspace.editing"),
            fila("Help", "help.discord"),
            fila("Help", "help.website"),
            fila("Help", "help.appPage"),
            fila("Help", "help.github"),
            fila("Help", "help.reportIssue"),
            Row::separator(&["Help"]),
            fila("Help", "help.systemInfo"),
            fila("Help", "app.checkForUpdates"),
            fila("Help", "app.about"),
        ];
        filtrar_filas(&mut rows);
        let ids: Vec<&str> = rows.iter().map(|r| r.command.id.as_str()).collect();
        assert_eq!(ids, ["window.workspace.editing", "help.systemInfo", "app.about"]);
    }

    #[test]
    fn d21_bloquea_upstream_y_deja_pasar_lo_de_d21() {
        for url in [crate::links::DISCORD, crate::links::WEBSITE, crate::links::APP_PAGE, crate::links::GITHUB, crate::links::ISSUES, crate::links::LINED_SCRIPT_HELP] {
            assert!(url_externa(url), "{url}");
        }
        for url in [crate::d21_atlas::ATLAS_URL, "https://drive.google.com/drive/folders/abc", "https://github.com/rodriguezvieira1993-crypto/d21-montaje"] {
            assert!(!url_externa(url), "{url}");
        }
        // Todos los enlaces del menú Ayuda de upstream están en la lista de comandos.
        for (id, _, url) in crate::links::ALL {
            assert_eq!(comando_externo(id), url_externa(url), "{id}");
        }
    }

    #[test]
    fn d21_acerca_sin_enlaces_externos() {
        use craft::ui::patterns::form_dialogs::AboutLink;
        let info = AboutInfo::new("D21 Montaje", "Editor", "0.1.0")
            .community(AboutLink::new("Discord", crate::links::DISCORD))
            .links([AboutLink::new("Sitio", crate::links::APP_PAGE), AboutLink::new("GitHub", crate::links::GITHUB), AboutLink::new("ATLAS", crate::d21_atlas::ATLAS_URL)]);
        let info = acerca_sin_externos(info);
        assert!(info.community.is_none());
        assert_eq!(info.links.len(), 1, "ATLAS se queda");
    }
}
