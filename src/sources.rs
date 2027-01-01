//! Fuentes de manga instalables.
//!
//! Panel no trae ninguna fuente adentro: cada una es un archivo .json chico que dice dónde buscar,
//! cómo leer la lista de capítulos y de dónde sacar las páginas (con selectores CSS). Un "repositorio"
//! es un index.json con la lista de esos archivos; se agrega pegando su dirección (o una ruta local)
//! en F3 › Fuentes. Las fuentes instaladas quedan en %APPDATA%\Panel\fuentes\<id>.json.
//!
//! Fuentes HTML (format "html", lo normal): "css" toma el texto; "css@attr" un atributo; "last:css" el último;
//! varias opciones se separan con " | " (gana la primera que dé algo). Selector vacío = el elemento mismo.
//!
//! Fuentes con API (format "json"): las reglas son rutas ("data", "attributes.title.en", "title.*" = el primer
//! valor, "tags[*]" = todos, "relationships[type=cover_art]" = el que cumpla) o plantillas con rutas entre
//! llaves: "https://sitio/{id}" ("{$.x}" lee desde la raíz de la respuesta, "{.}" es el valor mismo).
use crate::i18n::{self, tf};
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, RwLock};

// ============================== formato ==============================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Spec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub version: u32,
    /// Dirección principal (https://sitio.com). Las series y capítulos de este sitio usan esta fuente.
    pub base: String,
    /// Otros sitios que también son de esta fuente (por ejemplo donde están las imágenes).
    #[serde(default)]
    pub hosts: Vec<String>,
    /// Espera mínima entre pedidos al sitio (sé amable: los sitios chicos lo agradecen).
    #[serde(default)]
    pub delay_ms: u64,
    /// Encabezados para todos los pedidos (Referer, etc).
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    pub browse: Browse,
    pub chapters: Chapters,
    pub pages: Pages,
    #[serde(default)]
    pub details: Option<DetailsSpec>,
    #[serde(default)]
    pub filters: Filters,
    /// Filas extra de Explorar: nombre y orden.
    #[serde(default)]
    pub rows: Vec<Row>,
    /// Parte de la dirección que tienen las series (sirve para importar una página guardada). Ej: "/series/".
    #[serde(default)]
    pub series_path: String,
    /// Si la página de la serie trae un enlace a AniList (sirve para unir tu lista sola).
    #[serde(default)]
    pub anilist_links: bool,
    /// Solo para mayores (se avisa al instalar).
    #[serde(default)]
    pub nsfw: bool,
    /// "html" (páginas) o "json" (API).
    #[serde(default)]
    pub format: String,
    /// Opciones que elige quien la usa (por ejemplo el idioma). Cada elección define variables para las direcciones.
    #[serde(default)]
    pub options: Vec<SrcOption>,
    /// Tema del que sale el resto ("madara"): se completa al instalar, así que acá ya viene resuelto.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub extends: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SrcOption {
    pub id: String,
    pub name: String,
    pub choices: Vec<Choice>,
    #[serde(default)]
    pub default: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Choice {
    pub name: String,
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
    /// Varias a la vez (por ejemplo "Ambos" idiomas): el catálogo y la búsqueda se piden una vez con
    /// cada juego de variables y se mezclan. `vars` queda para lo demás (y para versiones viejas de Panel).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub each: Vec<BTreeMap<String, String>>,
}

impl Spec {
    fn json(&self) -> bool {
        self.format.eq_ignore_ascii_case("json")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Browse {
    /// Variables: {base} {query} {sort} {order} {offset} {page} {filters} y las de `vars`.
    pub url: String,
    #[serde(default = "d32")]
    pub page_size: usize,
    /// Cada resultado.
    pub item: String,
    pub title: String,
    #[serde(default = "d_href")]
    pub link: String,
    #[serde(default)]
    pub cover: String,
    /// Reemplazos en la dirección de la portada (por ejemplo miniatura → normal).
    #[serde(default)]
    pub cover_replace: Vec<[String; 2]>,
    /// Caracteres que se sacan del texto buscado.
    #[serde(default)]
    pub query_strip: String,
    /// Valores para {order}: [ascendente, descendente].
    #[serde(default)]
    pub order_values: Option<[String; 2]>,
    /// Si se busca con texto, {query_part} queda "&<este nombre>=<texto>" (y vacío si no se busca).
    #[serde(default)]
    pub query_param: String,
    /// Variables fijas extra para la dirección.
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
    /// Dirección para buscar con texto, si el sitio busca en otra página (mismas variables que `url`).
    #[serde(default)]
    pub search_url: String,
    /// Si el género va en la dirección y no como parámetro (WEBTOON Originals: /genres/romance), la
    /// página a usar cuando se elige uno; `{tag}` es el género elegido.
    #[serde(default)]
    pub tag_url: String,
    /// Si el enlace de cada resultado no va a la serie: se toma lo que está entre estos dos textos de `link`
    /// (por ejemplo el número de la serie dentro de la dirección de la portada) y se arma con `link_template`.
    #[serde(default)]
    pub link_between: Option<[String; 2]>,
    /// Plantilla para el enlace con {id} (y {base}).
    #[serde(default)]
    pub link_template: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Chapters {
    /// Variables: {series} (dirección de la serie) y {series_id}.
    pub url: String,
    /// Cómo sacar {series_id} de la dirección: lo que viene después de `after` hasta la próxima "/".
    #[serde(default)]
    pub id_after: String,
    pub item: String,
    pub name: String,
    #[serde(default = "d_href")]
    pub link: String,
    #[serde(default)]
    pub date: String,
    /// La página los lista del último al primero.
    #[serde(default)]
    pub newest_first: bool,
    /// API con páginas: cuántos trae cada pedido ({offset} avanza) y dónde dice el total.
    #[serde(default)]
    pub page_size: usize,
    #[serde(default)]
    pub total: String,
    /// Se saltean los que tengan algo en esta regla (por ejemplo capítulos que están en otro sitio).
    #[serde(default)]
    pub skip_if: String,
    /// Si dos traen lo mismo en esta regla (el número), queda el primero.
    #[serde(default)]
    pub dedupe: String,
    /// Ordenar por el número de `dedupe`.
    #[serde(default)]
    pub sort_by_number: bool,
    /// Si la lista viene en varias páginas: el enlace a la siguiente (por ejemplo "a.next@href").
    #[serde(default)]
    pub next_page: String,
    /// Si en `url` no aparece ningún capítulo: se pide esta dirección por POST (sitios WordPress que
    /// cargan la lista aparte, como "{series}/ajax/chapters/").
    #[serde(default)]
    pub post_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pages {
    /// Variables: {chapter} y {chapter_id}.
    pub url: String,
    #[serde(default)]
    pub id_after: String,
    /// JSON: la lista de imágenes y cómo armar cada dirección.
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub image: String,
    /// Se prueban en orden; gana el primero que encuentre 2 o más imágenes.
    #[serde(default)]
    pub images: Vec<String>,
    /// Atributos donde puede estar la imagen (las páginas con carga diferida usan data-src).
    #[serde(default = "d_img_attrs")]
    pub attrs: Vec<String>,
    /// Si no aparece nada, se pide de nuevo con estos encabezados.
    #[serde(default)]
    pub retry_headers: BTreeMap<String, String>,
    /// Último recurso: imágenes cuya dirección contenga alguna de estas palabras.
    #[serde(default)]
    pub fallback_contains: Vec<String>,
    /// Páginas que guardan la lista de imágenes como JSON en un atributo ("div[react=viewer]@data-pages"):
    /// se lee ese JSON y se usan `item` e `image` como en las fuentes con API.
    #[serde(default)]
    pub json_attr: String,
    /// Páginas que arman la lista con un script ("images": [...]): textos que van justo antes de la lista
    /// en el código de la página; se toma la lista que sigue y cada elemento es una imagen.
    #[serde(default)]
    pub script_after: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DetailsSpec {
    /// Dirección de la ficha (si no es la de la serie). Variables: {series} {series_id}.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub id_after: String,
    /// Regla para el número de AniList de la serie.
    #[serde(default)]
    pub anilist: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub synopsis: String,
    #[serde(default)]
    pub genres: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub year: String,
    /// Para fichas armadas como "Etiqueta: valor": cada `item` tiene un `label`;
    /// `fields` dice qué campo es cada etiqueta ("synopsis=p", "genres=a"...).
    #[serde(default)]
    pub labeled: Option<Labeled>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Labeled {
    pub item: String,
    pub label: String,
    pub fields: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Filters {
    /// Órdenes (nombre visible, valor). El primero es "Populares".
    #[serde(default)]
    pub sorts: Vec<[String; 2]>,
    /// Orden al buscar con texto.
    #[serde(default)]
    pub search_sort: String,
    #[serde(default)]
    pub types: Option<Group>,
    #[serde(default)]
    pub tags: Option<Group>,
    #[serde(default)]
    pub status: Option<Group>,
    /// Etiquetas que siempre se excluyen.
    #[serde(default)]
    pub always_exclude: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Group {
    pub param: String,
    #[serde(default)]
    pub exclude_param: String,
    /// (nombre visible, valor)
    #[serde(default)]
    pub options: Vec<[String; 2]>,
    /// O pedirlas al sitio (por ejemplo los géneros de una API).
    #[serde(default)]
    pub options_from: Option<OptionsFrom>,
    /// Valor que se manda si no se eligió ninguno (sitios que lo piden siempre, como WEBTOON con
    /// `genreTab=ALL`).
    #[serde(default)]
    pub default: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OptionsFrom {
    pub url: String,
    pub item: String,
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Row {
    pub name: String,
    pub sort: String,
}

fn d32() -> usize {
    32
}
fn d_href() -> String {
    "@href".into()
}
fn d_img_attrs() -> Vec<String> {
    vec!["src".into(), "data-src".into(), "data-lazy-src".into()]
}

/// index.json de un repositorio.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Repo {
    pub name: String,
    #[serde(default)]
    pub sources: Vec<RepoEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepoEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub version: u32,
    /// Archivo de la fuente, relativo al index.json (o dirección completa).
    pub file: String,
    #[serde(default)]
    pub nsfw: bool,
}

/// Lo que se le pide a una fuente (sirve igual para buscar y para el catálogo con filtros).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    /// Id de la fuente; vacío = la principal.
    pub src: String,
    pub text: String,
    pub sort: String,
    pub ascending: bool,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub status: Vec<String>,
    pub types: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub title: String,
    pub url: String,
    pub cover: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChapterRef {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub date: String,
}

// ============================== sugeridas ==============================

/// Repositorio oficial de fuentes de Panel (completalo al publicar, por ejemplo
/// "https://github.com/usuario/panel-fuentes"). Vacío = se busca una carpeta panel-fuentes junto al programa.
pub const PANEL_REPO: &str = "https://github.com/LoyOnDust/panel-fuentes";

/// Fuentes que se ofrecen con un clic: (id, nombre, de qué se trata).
pub const SUGGESTED: &[(&str, &str, &str)] = &[
    ("mangadex", "MangaDex", "Español, inglés y más · elegís el idioma"),
    ("weebcentral", "WeebCentral", "Inglés · catálogo enorme y al día"),
    ("mangapluscreators", "MANGA Plus Creators", "Español e inglés · mangas de autores de la comunidad (de Shueisha)"),
    ("webtoon-canvas", "WEBTOON CANVAS", "Español, inglés y más · webtoons y cómics de la comunidad"),
    ("webtoon-originals", "WEBTOON Originals", "Español, inglés y más · las series oficiales de WEBTOON (lo gratis)"),
];

/// Dónde está el repositorio de Panel (vacío si no hay).
pub fn panel_repo() -> String {
    if !PANEL_REPO.is_empty() {
        return PANEL_REPO.to_string();
    }
    let exe = std::env::current_exe().unwrap_or_default();
    for dir in exe.ancestors().skip(1).take(4) {
        let d = dir.join("panel-fuentes");
        if d.join("index.json").exists() {
            return d.to_string_lossy().into_owned();
        }
    }
    String::new()
}

pub fn suggested_entry(id: &str) -> Option<RepoEntry> {
    SUGGESTED.iter().find(|s| s.0 == id).map(|s| RepoEntry { id: s.0.into(), name: s.1.into(), lang: String::new(), version: 0, file: format!("{}.json", s.0), nsfw: false })
}

// ============================== instaladas ==============================

pub fn dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| ".".into()).join("Panel").join("fuentes")
}

fn cache() -> &'static RwLock<Vec<Spec>> {
    static C: OnceLock<RwLock<Vec<Spec>>> = OnceLock::new();
    C.get_or_init(|| RwLock::new(load_dir()))
}

fn main_id() -> &'static RwLock<String> {
    static M: OnceLock<RwLock<String>> = OnceLock::new();
    M.get_or_init(|| RwLock::new(String::new()))
}

fn load_dir() -> Vec<Spec> {
    let mut v: Vec<Spec> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|s| serde_json::from_str::<Spec>(&s).ok())
        .collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

pub fn reload() {
    *cache().write().unwrap_or_else(|e| e.into_inner()) = load_dir();
}

pub fn installed() -> Vec<Spec> {
    cache().read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Lo elegido en las opciones de cada fuente: id de fuente → id de opción → elección.
fn chosen() -> &'static RwLock<BTreeMap<String, BTreeMap<String, usize>>> {
    static O: OnceLock<RwLock<BTreeMap<String, BTreeMap<String, usize>>>> = OnceLock::new();
    O.get_or_init(Default::default)
}

pub fn set_options(m: &BTreeMap<String, BTreeMap<String, usize>>) {
    *chosen().write().unwrap_or_else(|e| e.into_inner()) = m.clone();
}

/// Qué elección está activa en una opción (la guardada o la de fábrica).
pub fn choice_of(spec: &Spec, opt: &SrcOption) -> usize {
    let m = chosen().read().unwrap_or_else(|e| e.into_inner());
    m.get(&spec.id).and_then(|o| o.get(&opt.id)).copied().unwrap_or(opt.default).min(opt.choices.len().saturating_sub(1))
}

/// Variables fijas de la fuente: {base} y las de las opciones elegidas.
fn spec_vars(spec: &Spec) -> Vec<(String, String)> {
    let mut v = vec![("base".to_string(), spec.base.trim_end_matches('/').to_string())];
    for o in &spec.options {
        if let Some(c) = o.choices.get(choice_of(spec, o)) {
            v.extend(c.vars.clone());
        }
    }
    v
}

/// Arma una dirección: variables propias + las de la fuente. En las API, los [] van codificados.
fn url_of(spec: &Spec, tpl: &str, own: &[(&str, String)]) -> String {
    let mut s = fill(tpl, own);
    for (k, v) in spec_vars(spec) {
        s = s.replace(&format!("{{{k}}}"), &v);
    }
    if spec.json() {
        if let Some((a, q)) = s.split_once('?') {
            s = format!("{a}?{}", q.replace('[', "%5B").replace(']', "%5D"));
        }
    }
    s
}

fn id_from(url: &str, after: &str) -> String {
    if after.is_empty() {
        return String::new();
    }
    url.split(after).nth(1).and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("").to_string()
}

/// Ya no hay fuente principal para el usuario (todo se mezcla); queda una "primera" por dentro para
/// lo que necesita una sola (el tamaño de página al mezclar, el orden de las filas).
pub fn set_main(id: &str) {
    *main_id().write().unwrap_or_else(|e| e.into_inner()) = id.to_string();
}

pub fn main() -> Option<Spec> {
    let id = main_id().read().unwrap_or_else(|e| e.into_inner()).clone();
    let all = cache().read().unwrap_or_else(|e| e.into_inner());
    all.iter().find(|s| s.id == id).or_else(|| all.first()).cloned()
}

pub fn by_id(id: &str) -> Option<Spec> {
    if id.is_empty() {
        return main();
    }
    cache().read().unwrap_or_else(|e| e.into_inner()).iter().find(|s| s.id == id).cloned()
}

fn host(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let h = rest.split(['/', '?', '#']).next().unwrap_or("").to_lowercase();
    h.strip_prefix("www.").map(String::from).unwrap_or(h)
}

/// Hosts de imágenes que aparecieron en cada fuente (para mandar sus encabezados al bajar).
fn seen_hosts() -> &'static Mutex<HashMap<String, String>> {
    static H: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remember_hosts<'a>(spec: &Spec, urls: impl Iterator<Item = &'a String>) {
    let mut m = seen_hosts().lock().unwrap_or_else(|e| e.into_inner());
    for u in urls {
        let h = host(u);
        if !h.is_empty() {
            m.entry(h).or_insert_with(|| spec.id.clone());
        }
    }
}

/// La fuente a la que pertenece una dirección (serie, capítulo o imagen).
pub fn for_url(url: &str) -> Option<Spec> {
    let h = host(url);
    if h.is_empty() {
        return None;
    }
    let all = cache().read().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = all.iter().find(|s| host(&s.base) == h || s.hosts.iter().any(|x| host(x) == h || h.ends_with(&format!(".{}", host(x))))) {
        return Some(s.clone());
    }
    let id = seen_hosts().lock().unwrap_or_else(|e| e.into_inner()).get(&h).cloned()?;
    all.iter().find(|s| s.id == id).cloned()
}

/// Encabezados para bajar algo de esa dirección (vacío si no es de ninguna fuente).
pub fn headers_for(url: &str) -> Vec<(String, String)> {
    for_url(url).map(|s| spec_headers(&s)).unwrap_or_default()
}

/// Los encabezados de la fuente, con {base} reemplazado (los temas dicen "Referer": "{base}/").
fn spec_headers(spec: &Spec) -> Vec<(String, String)> {
    spec.headers.iter().map(|(k, v)| (k.clone(), v.replace("{base}", spec.base.trim_end_matches('/')))).collect()
}

/// Nombre de la fuente de una serie ("WeebCentral"), para los textos.
pub fn name_for(url: &str) -> String {
    for_url(url).map(|s| s.name).unwrap_or_else(|| i18n::tr("la fuente").into())
}

/// Para los textos ("buscando en …"): la fuente si tenés una sola, si no "tus fuentes".
pub fn main_name() -> String {
    let all = installed();
    if all.len() == 1 {
        return all[0].name.clone();
    }
    i18n::tr("tus fuentes").into()
}

/// Títulos que no son títulos: a veces una página trae el texto de la imagen ("cover") en vez del nombre.
const GENERIC: [&str; 9] = ["cover", "portada", "tapa", "image", "imagen", "thumbnail", "thumb", "poster", "img"];

/// Arregla un título raro: le saca un " cover" del final y, si queda una palabra genérica o nada,
/// usa el nombre que figura en la dirección de la serie (en WeebCentral es el título real).
pub fn clean_title(title: &str, url: &str) -> String {
    let mut t = title.split_whitespace().collect::<Vec<_>>().join(" ");
    for g in GENERIC {
        let low = t.to_lowercase();
        for suf in [format!(" {g}"), format!(" - {g}"), format!(" · {g}")] {
            if low.ends_with(&suf) && t.len() > suf.len() {
                t.truncate(t.len() - suf.len());
                t = t.trim().to_string();
            }
        }
    }
    let low = t.to_lowercase();
    if t.is_empty() || GENERIC.contains(&low.as_str()) || t.starts_with("http") {
        if let Some(s) = slug_title(url) {
            return s;
        }
    }
    t
}

/// "https://sitio/series/01ABC/Zetman" → "Zetman" (si el final de la dirección es un nombre y no un código).
pub fn slug_title(url: &str) -> Option<String> {
    let path = url.split("://").nth(1).unwrap_or(url).split(['?', '#']).next().unwrap_or("");
    let last = path.split('/').filter(|s| !s.is_empty()).skip(1).last()?;
    let letters = last.chars().filter(|c| c.is_alphabetic()).count();
    let digits = last.chars().filter(|c| c.is_ascii_digit()).count();
    // un código (01J7…, uuid) no sirve como título
    if letters < 2 || digits > letters || (last.len() >= 20 && !last.contains(['-', '_', '%'])) {
        return None;
    }
    let dec = last.replace("%20", " ").replace("%27", "'").replace("%3A", ":").replace("%2C", ",");
    Some(dec.replace(['-', '_'], " ").split_whitespace().collect::<Vec<_>>().join(" "))
}

// ============================== repositorios ==============================

fn read_any(loc: &str) -> Result<String, String> {
    if loc.starts_with("http://") || loc.starts_with("https://") {
        crate::net::get_text(loc)
    } else {
        let p = loc.strip_prefix("file:").unwrap_or(loc);
        std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))
    }
}

/// Dirección completa del index.json (se acepta la carpeta o el repo de GitHub).
pub fn repo_index(loc: &str) -> String {
    let l = loc.trim().trim_end_matches('/');
    if l.ends_with(".json") {
        return l.to_string();
    }
    // github.com/usuario/repo → raw.githubusercontent.com/usuario/repo/HEAD/index.json
    if let Some(rest) = l.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() >= 2 {
            let sub = if parts.len() > 4 && parts[2] == "tree" { format!("{}/{}", parts[3], parts[4..].join("/")) } else { "HEAD".to_string() };
            return format!("https://raw.githubusercontent.com/{}/{}/{}/index.json", parts[0], parts[1], sub);
        }
    }
    if l.starts_with("http") {
        format!("{l}/index.json")
    } else {
        PathBuf::from(l).join("index.json").to_string_lossy().into_owned()
    }
}

pub fn fetch_repo(loc: &str) -> Result<Repo, String> {
    let idx = repo_index(loc);
    let txt = read_any(&idx)?;
    serde_json::from_str::<Repo>(&txt).map_err(|e| tf!("el index.json no se entiende: {e}", "the index.json doesn't make sense: {e}"))
}

fn sibling(index: &str, file: &str) -> String {
    if file.starts_with("http") || PathBuf::from(file).is_absolute() {
        return file.to_string();
    }
    if index.starts_with("http") {
        let base = index.rsplit_once('/').map(|(a, _)| a).unwrap_or(index);
        format!("{base}/{file}")
    } else {
        PathBuf::from(index).with_file_name(file).to_string_lossy().into_owned()
    }
}

/// Baja una fuente del repositorio, revisa que se entienda y la deja instalada.
/// Donde están los temas para todos (si el repo de la fuente no trae el suyo).
pub const THEMES_URL: &str = "https://raw.githubusercontent.com/LoyOnDust/panel-fuentes-plantilla/main/temas";

/// Junta `over` encima de `base` (los objetos se mezclan campo por campo; lo demás, gana `over`).
fn merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(bv) if bv.is_object() && v.is_object() => merge(bv, v),
                    _ => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

/// Si la fuente dice "extends": "madara", la completa con ese tema: primero el de la carpeta temas/
/// junto a la fuente (o al index.json), si no el de la plantilla pública. Lo que diga la fuente gana.
pub fn resolve_extends(txt: &str, origin: &str) -> Result<String, String> {
    let mut v: Value = serde_json::from_str(txt).map_err(|e| e.to_string())?;
    for _ in 0..3 {
        let Some(name) = v.get("extends").and_then(|x| x.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty()) else { break };
        if safe_id(&name) != name {
            return Err(tf!("tema raro: {name}", "odd theme: {name}"));
        }
        // junto al index.json (temas/) o, si la fuente está en fuentes/, un nivel más arriba
        let file = format!("temas/{name}.json");
        let up = origin.replace('\\', "/").rsplit_once("/fuentes/").map(|(root, _)| format!("{root}/{file}"));
        let theme_txt = read_any(&sibling(origin, &file))
            .or_else(|e| up.as_deref().map(read_any).unwrap_or(Err(e)))
            .or_else(|_| read_any(&format!("{THEMES_URL}/{name}.json"))).map_err(|_| tf!("no encontré el tema «{name}»", "theme «{name}» not found"))?;
        let mut theme: Value = serde_json::from_str(&theme_txt).map_err(|e| tf!("el tema «{name}» no se entiende: {e}", "theme «{name}» doesn't parse: {e}"))?;
        if let Some(o) = v.as_object_mut() {
            o.remove("extends");
            o.remove("$schema");
        }
        if let Some(t) = theme.as_object_mut() {
            t.remove("$schema");
            t.remove("version");
        }
        merge(&mut theme, v);
        v = theme;
    }
    if let Some(o) = v.as_object_mut() {
        o.remove("$schema");
    }
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

pub fn install(repo_loc: &str, entry: &RepoEntry) -> Result<Spec, String> {
    let idx = repo_index(repo_loc);
    let src = sibling(&idx, &entry.file);
    let txt = resolve_extends(&read_any(&src)?, &idx)?;
    let spec: Spec = serde_json::from_str(&txt).map_err(|e| format!("{}: {e}", entry.file))?;
    validate(&spec)?;
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    std::fs::write(dir().join(format!("{}.json", safe_id(&spec.id))), txt).map_err(|e| e.to_string())?;
    reload();
    Ok(spec)
}

pub fn uninstall(id: &str) {
    let _ = std::fs::remove_file(dir().join(format!("{}.json", safe_id(id))));
    reload();
}

fn safe_id(id: &str) -> String {
    id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect()
}

pub fn validate(s: &Spec) -> Result<(), String> {
    if s.id.is_empty() || safe_id(&s.id) != s.id {
        return Err(i18n::tr("el id tiene que ser letras, números, - o _").into());
    }
    if !s.base.starts_with("http") {
        return Err(i18n::tr("base tiene que ser una dirección http(s)").into());
    }
    for (what, q) in [("browse.item", &s.browse.item), ("chapters.item", &s.chapters.item)] {
        Selector::parse(q).map_err(|e| format!("{what}: selector inválido ({e:?})"))?;
    }
    for q in &s.pages.images {
        Selector::parse(q).map_err(|e| format!("pages.images: selector inválido ({e:?})"))?;
    }
    Ok(())
}

// ============================== lectura ==============================

fn sel(s: &str) -> Option<Selector> {
    Selector::parse(s).ok()
}

fn text_of(e: ElementRef) -> String {
    e.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Aplica una regla "css@attr" / "last:css" / "a | b" sobre un elemento.
fn pick(el: ElementRef, rule: &str) -> Option<String> {
    for alt in rule.split(" | ") {
        let mut r = alt.trim();
        let last = r.starts_with("last:");
        if last {
            r = &r[5..];
        }
        let (q, attr) = match r.rsplit_once('@') {
            Some((q, a)) => (q.trim(), Some(a.trim())),
            None => (r, None),
        };
        let found: Option<ElementRef> = if q.is_empty() {
            Some(el)
        } else {
            let s = sel(q)?;
            if last {
                el.select(&s).last()
            } else {
                el.select(&s).next()
            }
        };
        let Some(f) = found else { continue };
        let v = match attr {
            Some(a) => f.value().attr(a).map(|x| x.trim().to_string()),
            None => Some(text_of(f)),
        };
        if let Some(v) = v.filter(|v| !v.is_empty()) {
            return Some(v);
        }
    }
    None
}

fn abs(spec: &Spec, href: &str) -> String {
    let h = href.trim();
    if h.starts_with("http") {
        h.to_string()
    } else if let Some(r) = h.strip_prefix("//") {
        format!("https://{r}")
    } else {
        let base = spec.base.trim_end_matches('/');
        format!("{base}{}", if h.starts_with('/') { h.to_string() } else { format!("/{h}") })
    }
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn fill(tpl: &str, vars: &[(&str, String)]) -> String {
    let mut s = tpl.to_string();
    for (k, v) in vars {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

fn get(spec: &Spec, url: &str, extra: &BTreeMap<String, String>) -> Result<String, String> {
    let mut h: Vec<(String, String)> = spec_headers(spec);
    h.extend(extra.clone());
    crate::net::get_text_with(url, &h, spec.delay_ms)
}

pub fn browse_url(spec: &Spec, q: &Query, offset: usize) -> String {
    let b = &spec.browse;
    let clean: String = q.text.chars().map(|c| if b.query_strip.contains(c) { ' ' } else { c }).collect();
    let f = &spec.filters;
    let sort = if !q.sort.is_empty() {
        q.sort.clone()
    } else if !q.text.trim().is_empty() && !f.search_sort.is_empty() {
        f.search_sort.clone()
    } else {
        f.sorts.first().map(|s| s[1].clone()).unwrap_or_default()
    };
    let order = b.order_values.clone().map(|o| if q.ascending { o[0].clone() } else { o[1].clone() }).unwrap_or_default();
    let mut filt = String::new();
    let mut add = |param: &str, vals: &[String], default: &str| {
        if param.is_empty() {
            return;
        }
        if vals.is_empty() && !default.is_empty() {
            filt += &format!("&{param}={}", enc(default));
        }
        for v in vals {
            filt += &format!("&{param}={}", enc(v));
        }
    };
    if let Some(g) = &f.types {
        add(&g.param, &q.types, &g.default);
    }
    if let Some(g) = &f.status {
        add(&g.param, &q.status, &g.default);
    }
    if let Some(g) = &f.tags {
        add(&g.param, &q.include, &g.default);
        let ex: Vec<String> = q.exclude.iter().cloned().chain(f.always_exclude.iter().cloned()).collect();
        add(&g.exclude_param, &ex, "");
    }
    let ps = b.page_size.max(1);
    let query_part = if clean.trim().is_empty() || b.query_param.is_empty() { String::new() } else { format!("&{}={}", b.query_param, enc(clean.trim())) };
    let mut vars: Vec<(&str, String)> = vec![
        ("query", enc(clean.trim())),
        ("query_part", query_part),
        ("sort", enc(&sort)),
        ("sort_raw", sort.clone()),
        ("order", order),
        ("offset", offset.to_string()),
        ("page", (offset / ps + 1).to_string()),
        ("filters", filt),
    ];
    for (k, v) in &b.vars {
        vars.push((k.as_str(), v.clone()));
    }
    if let Some(tag) = q.include.first().filter(|_| !b.tag_url.is_empty() && clean.trim().is_empty()) {
        vars.push(("tag", enc(tag)));
        return url_of(spec, &b.tag_url, &vars);
    }
    let tpl = if !clean.trim().is_empty() && !b.search_url.is_empty() { &b.search_url } else { &b.url };
    url_of(spec, tpl, &vars)
}

/// Una tanda del catálogo o de una búsqueda.
/// `src` de una búsqueda en todas las fuentes juntas.
pub const ALL: &str = "*";

/// Busca o recorre el catálogo. Sin fuente (o con `ALL`) pregunta a todas las instaladas a la vez y
/// mezcla lo que traen; los órdenes y filtros son de cada sitio, así que ahí se usa el de cada uno.
pub fn browse(q: &Query, offset: usize) -> Result<Vec<Item>, String> {
    if q.src.is_empty() || q.src == ALL {
        let step = main().map(|s| s.browse.page_size.max(1)).unwrap_or(20);
        let page = offset / step;
        let text = q.text.trim().to_string();
        return from_all(|s| {
            let sort = if text.is_empty() { s.filters.sorts.first().map(|x| x[1].clone()).unwrap_or_default() } else { s.filters.search_sort.clone() };
            let qq = Query { src: s.id.clone(), text: text.clone(), sort, ..Default::default() };
            Some(browse_with(s, &qq, page * s.browse.page_size))
        });
    }
    let spec = by_id(&q.src).ok_or(i18n::tr("no hay fuentes instaladas: agregá una en F3 › Fuentes"))?;
    browse_with(&spec, q, offset)
}

pub fn browse_with(spec: &Spec, q: &Query, offset: usize) -> Result<Vec<Item>, String> {
    // una opción con varias elecciones a la vez ("Ambos"): una tanda por cada una, intercaladas
    let multi = spec.options.iter().enumerate().find_map(|(oi, o)| o.choices.get(choice_of(spec, o)).filter(|c| !c.each.is_empty()).map(|c| (oi, choice_of(spec, o), c.each.clone())));
    if let Some((oi, ci, each)) = multi {
        let mut lists = vec![];
        let mut err = None;
        for vars in each {
            let mut one = spec.clone();
            one.options[oi].choices[ci].vars = vars;
            one.options[oi].choices[ci].each.clear();
            match browse_with(&one, q, offset) {
                Ok(v) => lists.push(v),
                Err(e) => err = Some(e),
            }
        }
        if lists.is_empty() {
            return Err(err.unwrap_or_default());
        }
        return Ok(interleave(&lists));
    }
    load_group_options(spec);
    let html = get(spec, &browse_url(spec, q, offset), &BTreeMap::new())?;
    let out = if spec.json() { parse_browse_json(spec, &html)? } else { parse_browse(spec, &html) };
    remember_hosts(spec, out.iter().map(|i| &i.cover));
    Ok(out)
}

/// Uno de cada lista por turno (así "Ambos" muestra los dos idiomas mezclados), sin repetidos.
fn interleave(lists: &[Vec<Item>]) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    let longest = lists.iter().map(|l| l.len()).max().unwrap_or(0);
    for i in 0..longest {
        for l in lists {
            if let Some(it) = l.get(i) {
                if !out.iter().any(|o| o.url == it.url) {
                    out.push(it.clone());
                }
            }
        }
    }
    out
}

pub fn parse_browse(spec: &Spec, html: &str) -> Vec<Item> {
    let b = &spec.browse;
    let doc = Html::parse_document(html);
    let Some(item) = sel(&b.item) else { return vec![] };
    let mut out = vec![];
    for el in doc.select(&item) {
        let Some(mut href) = pick(el, &b.link) else { continue };
        if let Some([a, z]) = &b.link_between {
            let Some(id) = href.split_once(a.as_str()).map(|(_, r)| r.split(z.as_str()).next().unwrap_or(r).to_string()).filter(|x| !x.is_empty()) else { continue };
            href = fill(&b.link_template, &[("id", id), ("base", spec.base.trim_end_matches('/').to_string())]);
        }
        let title = pick(el, &b.title).unwrap_or_default();
        let mut cover = if b.cover.is_empty() { String::new() } else { pick(el, &b.cover).unwrap_or_default() };
        // srcset: "url 1x, url2 2x" → la primera
        if let Some(first) = cover.split(',').next() {
            cover = first.split_whitespace().next().unwrap_or("").to_string();
        }
        for [a, z] in &b.cover_replace {
            cover = cover.replace(a, z);
        }
        if !cover.is_empty() {
            cover = abs(spec, &cover);
        }
        let url = abs(spec, &href);
        let title = clean_title(&title, &url);
        if !title.is_empty() {
            out.push(Item { title, url, cover });
        }
    }
    out
}

fn series_id(spec: &Spec, series_url: &str) -> String {
    id_from(series_url, &spec.chapters.id_after)
}

/// Capítulos de una serie, del primero al último.
pub fn chapters(series_url: &str) -> Result<Vec<ChapterRef>, String> {
    let spec = for_url(series_url).ok_or_else(|| tf!("ninguna fuente instalada lee {}", "no installed source reads {}", host(series_url)))?;
    chapters_with(&spec, series_url)
}

/// Lo mismo con una fuente dada (sirve para probar una que todavía no está instalada).
pub fn chapters_with(spec: &Spec, series_url: &str) -> Result<Vec<ChapterRef>, String> {
    let spec = spec.clone();
    let c = &spec.chapters;
    let id = series_id(&spec, series_url);
    if !c.id_after.is_empty() && id.is_empty() {
        return Err(i18n::tr("dirección de serie rara").into());
    }
    let own = |off: usize| vec![("series", series_url.trim_end_matches('/').to_string()), ("series_id", id.clone()), ("offset", off.to_string())];
    let out = if spec.json() {
        let mut all = vec![];
        let mut off = 0;
        for _ in 0..40 {
            let txt = get(&spec, &url_of(&spec, &c.url, &own(off)), &BTreeMap::new())?;
            let (mut part, total) = parse_chapters_json(&spec, &txt)?;
            let n = part.len();
            all.append(&mut part);
            off += c.page_size;
            if c.page_size == 0 || n == 0 || off >= total {
                break;
            }
        }
        finish_json_chapters(&spec, all)
    } else {
        let first = url_of(&spec, &c.url, &own(0));
        let mut html = get(&spec, &first, &BTreeMap::new())?;
        let mut all = parse_chapters(&spec, &html);
        if all.is_empty() && !c.post_url.is_empty() {
            let mut h: Vec<(String, String)> = spec_headers(&spec);
            h.retain(|(k, _)| !k.eq_ignore_ascii_case("referer"));
            h.push(("Referer".into(), series_url.to_string()));
            if let Ok(txt) = crate::net::post_text_with(&url_of(&spec, &c.post_url, &own(0)), &h, spec.delay_ms) {
                all = parse_chapters(&spec, &txt);
                html = txt;
            }
        }
        // lista en varias páginas: se siguen los enlaces "siguiente" (con un tope)
        if !c.next_page.is_empty() {
            let mut seen = std::collections::HashSet::from([first.clone()]);
            for _ in 0..60 {
                let doc = Html::parse_document(&html);
                let Some(next) = pick(doc.root_element(), &c.next_page).filter(|h| !h.starts_with("javascript")) else { break };
                // "?page=2" es relativo a la página de la serie
                let next = if next.starts_with('?') { format!("{}{next}", first.split('?').next().unwrap_or(&first)) } else { abs(&spec, &next) };
                if !seen.insert(next.clone()) {
                    break;
                }
                html = get(&spec, &next, &BTreeMap::new())?;
                let part = parse_chapters(&spec, &html);
                if part.is_empty() {
                    break;
                }
                all.extend(part);
            }
        }
        all
    };
    if out.is_empty() {
        return Err(i18n::tr("no encontré capítulos (¿cambió la página o no hay en tu idioma?)").into());
    }
    Ok(out)
}

pub fn parse_chapters(spec: &Spec, html: &str) -> Vec<ChapterRef> {
    let c = &spec.chapters;
    let doc = Html::parse_document(html);
    let Some(item) = sel(&c.item) else { return vec![] };
    let mut out: Vec<ChapterRef> = doc
        .select(&item)
        .filter_map(|el| {
            let href = pick(el, &c.link)?;
            let name = pick(el, &c.name)?;
            let date = if c.date.is_empty() { String::new() } else { pick(el, &c.date).unwrap_or_default() };
            Some(ChapterRef { name, url: abs(spec, &href), date })
        })
        .collect();
    if c.newest_first {
        out.reverse();
    }
    out
}

/// Direcciones de las imágenes de un capítulo.
pub fn pages(chapter_url: &str) -> Result<Vec<String>, String> {
    let spec = for_url(chapter_url).ok_or_else(|| tf!("ninguna fuente instalada lee {}", "no installed source reads {}", host(chapter_url)))?;
    pages_with(&spec, chapter_url)
}

/// Lo mismo con una fuente dada (sirve para probar una que todavía no está instalada).
pub fn pages_with(spec: &Spec, chapter_url: &str) -> Result<Vec<String>, String> {
    let spec = spec.clone();
    let own = vec![("chapter", chapter_url.trim_end_matches('/').to_string()), ("chapter_id", id_from(chapter_url, &spec.pages.id_after))];
    let url = url_of(&spec, &spec.pages.url, &own);
    let html = get(&spec, &url, &BTreeMap::new())?;
    let mut out = if spec.json() { parse_pages_json(&spec, &html)? } else { parse_pages(&spec, &html) };
    let mut html2 = String::new();
    if out.is_empty() && !spec.pages.retry_headers.is_empty() {
        html2 = get(&spec, &url, &spec.pages.retry_headers)?;
        out = if spec.json() { parse_pages_json(&spec, &html2)? } else { parse_pages(&spec, &html2) };
    }
    if out.is_empty() {
        let dump = crate::store::Store::path().with_file_name("debug_paginas.html");
        let _ = std::fs::write(&dump, format!("<!-- {url} -->\n{html}\n<!-- reintento -->\n{html2}"));
        return Err(tf!("no encontré páginas · guardé lo que llegó en {}", "no pages found · saved what arrived in {}", dump.display()));
    }
    remember_hosts(&spec, out.iter());
    Ok(out)
}

/// Base64 común (lo justo para leer scripts escondidos; lo que no entiende lo saltea).
fn b64_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0u32);
    for c in s.bytes().filter_map(val) {
        acc = (acc << 6) | c;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// La lista JSON ("[...]" o "{...}") que empieza después de `marker` en `txt`.
fn json_after(txt: &str, marker: &str) -> Option<Value> {
    let at = txt.find(marker)? + marker.len();
    let rest = &txt[at..];
    let start = rest.find(['[', '{'])?;
    let (open, close) = if rest[start..].starts_with('[') { ('[', ']') } else { ('{', '}') };
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (i, ch) in rest[start..].char_indices() {
        if in_str {
            match ch {
                _ if esc => esc = false,
                '\\' => esc = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return serde_json::from_str(&rest[start..start + i + 1]).ok();
                }
            }
            _ => {}
        }
    }
    None
}

pub fn parse_pages(spec: &Spec, html: &str) -> Vec<String> {
    if !spec.pages.script_after.is_empty() {
        // a veces el script viene escondido en base64 (src="data:text/javascript;base64,...")
        let mut txt = html.to_string();
        for part in html.split("data:text/javascript;base64,").skip(1) {
            let b64: String = part.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=')).collect();
            txt.push_str(&String::from_utf8_lossy(&b64_decode(&b64)));
        }
        for m in &spec.pages.script_after {
            if let Some(Value::Array(a)) = json_after(&txt, m) {
                let v: Vec<String> = a.iter().filter_map(|x| x.as_str().map(|s| s.to_string()).or_else(|| jpick(x, x, &spec.pages.image))).filter(|s| !s.is_empty()).map(|u| abs(spec, &u)).collect();
                if v.len() >= 2 {
                    return v;
                }
            }
        }
    }
    let doc = Html::parse_document(html);
    if !spec.pages.json_attr.is_empty() {
        if let Some(txt) = pick(doc.root_element(), &spec.pages.json_attr) {
            if let Ok(root) = jroot(&txt) {
                let p = &spec.pages;
                let v: Vec<String> = jitems(&root, &p.item).into_iter().filter_map(|el| jpick(el, &root, &p.image)).map(|u| abs(spec, &u)).collect();
                if !v.is_empty() {
                    return v;
                }
            }
        }
    }
    let src = |e: ElementRef| -> Option<String> { spec.pages.attrs.iter().find_map(|a| e.value().attr(a).filter(|s| !s.trim().is_empty() && !s.starts_with("data:"))).map(|s| abs(spec, s)) };
    for q in &spec.pages.images {
        let Some(s) = sel(q) else { continue };
        let v: Vec<String> = doc.select(&s).filter_map(src).collect();
        if v.len() >= 2 {
            return dedup(v);
        }
    }
    if !spec.pages.fallback_contains.is_empty() {
        let v: Vec<String> = doc
            .select(&sel("img").expect("img"))
            .filter_map(src)
            .filter(|s| {
                let l = s.to_lowercase();
                spec.pages.fallback_contains.iter().any(|w| l.contains(&w.to_lowercase())) && !l.contains("cover") && !l.contains("logo") && !l.contains("avatar")
            })
            .collect();
        if v.len() >= 2 {
            return dedup(v);
        }
    }
    vec![]
}

fn dedup(v: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    v.into_iter().filter(|x| seen.insert(x.clone())).collect()
}

/// Ficha desde la página de la serie (por si no está en AniList).
pub fn details(series_url: &str) -> Result<crate::net::Details, String> {
    let spec = for_url(series_url).ok_or(i18n::tr("sin fuente"))?;
    details_with(&spec, series_url)
}

/// Lo mismo con una fuente dada (sirve para probar una que todavía no está instalada).
pub fn details_with(spec: &Spec, series_url: &str) -> Result<crate::net::Details, String> {
    let spec = spec.clone();
    if spec.json() {
        return details_json(&spec, series_url);
    }
    let html = get(&spec, series_url, &BTreeMap::new())?;
    let mut d = crate::net::Details { ani_id: if spec.anilist_links { find_anilist_id(&html) } else { None }, ..Default::default() };
    let Some(ds) = spec.details.clone() else {
        return if d.ani_id.is_some() { Ok(d) } else { Err(i18n::tr("esta fuente no tiene ficha").into()) };
    };
    let doc = Html::parse_document(&html);
    let root = doc.root_element();
    let one = |r: &str| if r.is_empty() { None } else { pick(root, r) };
    if let Some(v) = one(&ds.title) {
        d.title = v;
    }
    if let Some(v) = one(&ds.synopsis) {
        d.synopsis = v;
    }
    if !ds.genres.is_empty() {
        if let Some(s) = sel(&ds.genres) {
            d.genres = root.select(&s).map(text_of).filter(|x| !x.is_empty()).collect();
        }
    }
    if let Some(v) = one(&ds.status) {
        d.status = crate::net::estado_es(&v);
    }
    if let Some(v) = one(&ds.kind) {
        d.kind = v;
    }
    if let Some(v) = one(&ds.year) {
        d.year = v.trim().parse().ok();
    }
    if let Some(l) = &ds.labeled {
        if let (Some(item), Some(label)) = (sel(&l.item), sel(&l.label)) {
            for it in root.select(&item) {
                let Some(lab) = it.select(&label).next().map(text_of) else { continue };
                for (key, rule) in &l.fields {
                    if !lab.starts_with(key.as_str()) {
                        continue;
                    }
                    let (field, q) = rule.split_once('=').unwrap_or((rule.as_str(), ""));
                    let Some(qs) = sel(if q.is_empty() { "*" } else { q }) else { continue };
                    match field {
                        "genres" => d.genres = it.select(&qs).map(text_of).filter(|x| !x.is_empty()).collect(),
                        _ => {
                            let v = it.select(&qs).next().map(text_of).unwrap_or_default();
                            match field {
                                "synopsis" => d.synopsis = v,
                                "status" => d.status = crate::net::estado_es(&v),
                                "kind" => d.kind = v,
                                "year" => d.year = v.trim().parse().ok(),
                                "title" => d.title = v,
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }
    if d.synopsis.is_empty() && d.title.is_empty() && d.ani_id.is_none() {
        return Err(i18n::tr("no pude leer la ficha").into());
    }
    Ok(d)
}

/// El enlace a AniList que trae la página de la serie (si la fuente lo tiene).
pub fn anilist_id(series_url: &str) -> Result<Option<i64>, String> {
    let spec = for_url(series_url).ok_or(i18n::tr("sin fuente"))?;
    if spec.json() {
        return Ok(if spec.details.as_ref().is_some_and(|d| !d.anilist.is_empty()) { details_json(&spec, series_url)?.ani_id } else { None });
    }
    if !spec.anilist_links {
        return Ok(None);
    }
    let html = get(&spec, series_url, &BTreeMap::new())?;
    Ok(find_anilist_id(&html))
}

pub fn find_anilist_id(html: &str) -> Option<i64> {
    let mut rest = html;
    while let Some(pos) = rest.find("anilist.co/manga/") {
        let after = &rest[pos + "anilist.co/manga/".len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(id) = digits.parse::<i64>() {
            return Some(id);
        }
        rest = after;
    }
    None
}

/// Series de una página guardada con Ctrl+S, de cualquier fuente instalada que la reconozca.
pub fn series_from_saved_page(html: &str) -> Vec<Item> {
    let doc = Html::parse_document(html);
    let (img_sel, src_sel) = (sel("img").expect("img"), sel("source").expect("source"));
    let mut out: Vec<Item> = vec![];
    for spec in installed().into_iter().filter(|s| !s.series_path.is_empty()) {
        let Some(a_sel) = sel(&format!("a[href*=\"{}\"]", spec.series_path)) else { continue };
        for a in doc.select(&a_sel) {
            let Some(href) = a.value().attr("href") else { continue };
            let full = abs(&spec, href);
            if host(&full) != host(&spec.base) {
                continue;
            }
            let Some(rest) = full.split(spec.series_path.as_str()).nth(1) else { continue };
            let parts: Vec<&str> = rest.split(['/', '?', '#']).collect();
            if parts.is_empty() || parts[0].is_empty() {
                continue;
            }
            let tail = parts.get(1).filter(|s| !s.is_empty()).map(|s| format!("/{s}")).unwrap_or_default();
            let url = format!("{}{}{}{}", spec.base.trim_end_matches('/'), spec.series_path, parts[0], tail);
            let mut title = clean_title(&text_of(a), &url);
            if title.is_empty() {
                title = clean_title(a.select(&img_sel).next().and_then(|i| i.value().attr("alt")).unwrap_or(""), &url);
            }
            if title.is_empty() {
                title = parts.get(1).unwrap_or(&parts[0]).replace('-', " ");
            }
            let mut cover = a
                .select(&src_sel)
                .next()
                .and_then(|s| s.value().attr("srcset"))
                .or_else(|| a.select(&img_sel).next().and_then(|i| i.value().attr("src")).filter(|s| s.starts_with("http")))
                .unwrap_or("")
                .to_string();
            for [x, z] in &spec.browse.cover_replace {
                cover = cover.replace(x, z);
            }
            if let Some(prev) = out.iter_mut().find(|w| w.url == url) {
                if prev.cover.is_empty() {
                    prev.cover = cover;
                }
                if prev.title.len() < title.len() && title.len() < 120 {
                    prev.title = title;
                }
            } else {
                out.push(Item { title: title.chars().take(120).collect(), url, cover });
            }
        }
    }
    out
}

// ============================== API (JSON) ==============================

use serde_json::Value;

#[derive(Debug, Clone)]
enum Seg {
    Key(String),
    All,
    Values,
    Index(usize),
    Filter(String, String),
}

fn jparse(path: &str) -> Vec<Seg> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut chars = path.trim().chars().peekable();
    let push = |cur: &mut String, out: &mut Vec<Seg>| {
        if cur == "*" {
            out.push(Seg::Values);
        } else if !cur.is_empty() {
            out.push(Seg::Key(cur.clone()));
        }
        cur.clear();
    };
    while let Some(c) = chars.next() {
        match c {
            '.' => push(&mut cur, &mut out),
            '[' => {
                push(&mut cur, &mut out);
                let mut inside = String::new();
                for d in chars.by_ref() {
                    if d == ']' {
                        break;
                    }
                    inside.push(d);
                }
                let inside = inside.trim();
                if inside == "*" || inside.is_empty() {
                    out.push(Seg::All);
                } else if let Ok(n) = inside.parse::<usize>() {
                    out.push(Seg::Index(n));
                } else if let Some((k, v)) = inside.split_once('=') {
                    out.push(Seg::Filter(k.trim().to_string(), v.trim().to_string()));
                }
            }
            _ => cur.push(c),
        }
    }
    push(&mut cur, &mut out);
    out
}

fn jget<'a>(v: &'a Value, path: &str) -> Vec<&'a Value> {
    let mut cur: Vec<&Value> = vec![v];
    for seg in jparse(path) {
        let mut next = vec![];
        for x in cur {
            match &seg {
                Seg::Key(k) => {
                    if let Some(y) = x.get(k.as_str()) {
                        next.push(y);
                    }
                }
                Seg::All => {
                    if let Some(a) = x.as_array() {
                        next.extend(a.iter());
                    }
                }
                Seg::Values => match x {
                    Value::Object(m) => next.extend(m.values()),
                    Value::Array(a) => next.extend(a.iter()),
                    _ => {}
                },
                Seg::Index(n) => {
                    if let Some(y) = x.get(*n) {
                        next.push(y);
                    }
                }
                Seg::Filter(k, want) => {
                    if let Some(a) = x.as_array() {
                        next.extend(a.iter().filter(|e| jget(e, k).first().and_then(|z| jstr(z)).is_some_and(|z| z == *want)));
                    }
                }
            }
        }
        cur = next;
    }
    cur
}

fn jstr(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Una regla sobre un elemento: ruta o plantilla, con alternativas " | ".
fn jpick(item: &Value, root: &Value, rule: &str) -> Option<String> {
    for alt in rule.split(" | ") {
        let alt = alt.trim();
        if alt.is_empty() {
            continue;
        }
        if alt.contains('{') {
            let mut out = String::new();
            let mut rest = alt;
            let mut ok = true;
            while let Some(a) = rest.find('{') {
                out.push_str(&rest[..a]);
                let Some(b) = rest[a..].find('}') else { break };
                let path = &rest[a + 1..a + b];
                let val = if path == "." {
                    jstr(item)
                } else if let Some(p) = path.strip_prefix("$.") {
                    jget(root, p).into_iter().find_map(jstr)
                } else {
                    jget(item, path).into_iter().find_map(jstr)
                };
                match val {
                    Some(v) => out.push_str(&v),
                    None => {
                        ok = false;
                        break;
                    }
                }
                rest = &rest[a + b + 1..];
            }
            if ok {
                out.push_str(rest);
                return Some(out);
            }
        } else if let Some(v) = jget(item, alt).into_iter().find_map(jstr) {
            return Some(v);
        }
    }
    None
}

fn jall(item: &Value, rule: &str) -> Vec<String> {
    jget(item, rule).into_iter().filter_map(jstr).collect()
}

/// Los elementos de una lista (si la ruta da una lista, sus elementos).
fn jitems<'a>(root: &'a Value, path: &str) -> Vec<&'a Value> {
    jget(root, path).into_iter().flat_map(|v| match v.as_array() {
        Some(a) => a.iter().collect::<Vec<_>>(),
        None => vec![v],
    }).collect()
}

fn jroot(txt: &str) -> Result<Value, String> {
    serde_json::from_str(txt).map_err(|_| {
        let head: String = txt.chars().take(120).collect();
        tf!("la API no devolvió datos ({head}…)", "the API returned no data ({head}…)")
    })
}

pub fn parse_browse_json(spec: &Spec, txt: &str) -> Result<Vec<Item>, String> {
    let root = jroot(txt)?;
    let b = &spec.browse;
    Ok(jitems(&root, &b.item)
        .into_iter()
        .filter_map(|el| {
            let url = abs(spec, &jpick(el, &root, &b.link)?);
            let title = clean_title(&jpick(el, &root, &b.title)?, &url);
            let mut cover = if b.cover.is_empty() { String::new() } else { jpick(el, &root, &b.cover).unwrap_or_default() };
            for [a, z] in &b.cover_replace {
                cover = cover.replace(a, z);
            }
            Some(Item { title, url, cover })
        })
        .collect())
}

/// Una tanda de capítulos y el total que dice la API.
pub fn parse_chapters_json(spec: &Spec, txt: &str) -> Result<(Vec<(ChapterRef, String)>, usize), String> {
    let root = jroot(txt)?;
    let c = &spec.chapters;
    let total = if c.total.is_empty() { 0 } else { jpick(&root, &root, &c.total).and_then(|t| t.parse().ok()).unwrap_or(0) };
    let v = jitems(&root, &c.item)
        .into_iter()
        .filter(|el| c.skip_if.is_empty() || jpick(el, &root, &c.skip_if).is_none())
        .filter_map(|el| {
            let name = jpick(el, &root, &c.name)?;
            let url = abs(spec, &jpick(el, &root, &c.link)?);
            let date = if c.date.is_empty() { String::new() } else { jpick(el, &root, &c.date).unwrap_or_default() };
            let key = if c.dedupe.is_empty() { String::new() } else { jpick(el, &root, &c.dedupe).unwrap_or_default() };
            Some((ChapterRef { name, url, date }, key))
        })
        .collect();
    Ok((v, total))
}

fn finish_json_chapters(spec: &Spec, v: Vec<(ChapterRef, String)>) -> Vec<ChapterRef> {
    let c = &spec.chapters;
    let mut seen = std::collections::HashSet::new();
    let mut v: Vec<(ChapterRef, String)> = v.into_iter().filter(|(_, k)| k.is_empty() || seen.insert(k.clone())).collect();
    if c.sort_by_number {
        v.sort_by(|a, b| {
            let (x, y) = (a.1.parse::<f64>().unwrap_or(-1.0), b.1.parse::<f64>().unwrap_or(-1.0));
            x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let mut out: Vec<ChapterRef> = v.into_iter().map(|(c, _)| c).collect();
    if c.newest_first {
        out.reverse();
    }
    out
}

pub fn parse_pages_json(spec: &Spec, txt: &str) -> Result<Vec<String>, String> {
    let root = jroot(txt)?;
    let p = &spec.pages;
    Ok(jitems(&root, &p.item).into_iter().filter_map(|el| jpick(el, &root, &p.image)).map(|u| abs(spec, &u)).collect())
}

fn details_json(spec: &Spec, series_url: &str) -> Result<crate::net::Details, String> {
    let ds = spec.details.clone().ok_or(i18n::tr("esta fuente no tiene ficha"))?;
    let id = id_from(series_url, if ds.id_after.is_empty() { &spec.chapters.id_after } else { &ds.id_after });
    let url = if ds.url.is_empty() { series_url.to_string() } else { url_of(spec, &ds.url, &[("series", series_url.to_string()), ("series_id", id)]) };
    let root = jroot(&get(spec, &url, &BTreeMap::new())?)?;
    // las reglas también pueden usar las variables de las opciones (por ejemplo la sinopsis en tu idioma)
    let vars = spec_vars(spec);
    let with_vars = |r: &str| vars.iter().fold(r.to_string(), |acc, (k, v)| acc.replace(&format!("{{{k}}}"), v));
    let one = |r: &str| if r.is_empty() { None } else { jpick(&root, &root, &with_vars(r)) };
    let mut d = crate::net::Details { ..Default::default() };
    d.title = one(&ds.title).unwrap_or_default();
    d.synopsis = one(&ds.synopsis).unwrap_or_default();
    if !ds.genres.is_empty() {
        d.genres = jall(&root, &ds.genres);
    }
    if let Some(v) = one(&ds.status) {
        d.status = crate::net::estado_es(&v);
    }
    d.kind = one(&ds.kind).unwrap_or_default();
    d.year = one(&ds.year).and_then(|y| y.parse().ok());
    d.ani_id = one(&ds.anilist).and_then(|a| a.parse().ok());
    Ok(d)
}

/// Opciones de filtro que se piden al sitio (se guardan mientras Panel está abierto).
fn fetched_opts() -> &'static Mutex<HashMap<String, Vec<(String, String)>>> {
    static F: OnceLock<Mutex<HashMap<String, Vec<(String, String)>>>> = OnceLock::new();
    F.get_or_init(Default::default)
}

fn load_group_options(spec: &Spec) {
    for (which, g) in [("types", &spec.filters.types), ("tags", &spec.filters.tags), ("status", &spec.filters.status)] {
        let Some(from) = g.as_ref().and_then(|g| g.options_from.clone()) else { continue };
        let key = format!("{}/{which}", spec.id);
        if fetched_opts().lock().unwrap_or_else(|e| e.into_inner()).contains_key(&key) {
            continue;
        }
        let Ok(txt) = get(spec, &url_of(spec, &from.url, &[]), &BTreeMap::new()) else { continue };
        let Ok(root) = jroot(&txt) else { continue };
        let mut v: Vec<(String, String)> = jitems(&root, &from.item).into_iter().filter_map(|el| Some((jpick(el, &root, &from.name)?, jpick(el, &root, &from.value)?))).collect();
        v.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        fetched_opts().lock().unwrap_or_else(|e| e.into_inner()).insert(key, v);
    }
}

/// Opciones de un grupo de filtros ("types", "tags", "status"): las escritas o las que se pidieron al sitio.
pub fn group_options(spec: &Spec, which: &str) -> Vec<(String, String)> {
    let g = match which {
        "types" => &spec.filters.types,
        "tags" => &spec.filters.tags,
        _ => &spec.filters.status,
    };
    let Some(g) = g else { return vec![] };
    if !g.options.is_empty() {
        return g.options.iter().map(|o| (o[0].clone(), o[1].clone())).collect();
    }
    fetched_opts().lock().unwrap_or_else(|e| e.into_inner()).get(&format!("{}/{which}", spec.id)).cloned().unwrap_or_default()
}

/// Nombre en castellano de un género (los sitios los dan en inglés).
/// Mezcla listas de varias fuentes en una sola: una de cada una por turno (la primera fuente
/// arranca), sin repetir la misma serie aunque esté en dos fuentes.
pub fn mix(lists: Vec<Vec<Item>>) -> Vec<Item> {
    let key = |t: &str| t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    let longest = lists.iter().map(|v| v.len()).max().unwrap_or(0);
    for k in 0..longest {
        for v in &lists {
            if let Some(it) = v.get(k) {
                if seen.insert(key(&it.title)) {
                    out.push(it.clone());
                }
            }
        }
    }
    out
}

/// Lo mismo pedido a cada fuente instalada a la vez (la principal primero) y mezclado.
/// Si alguna falla se usan las demás; si fallan todas, vuelve el primer error.
pub fn from_all(each: impl Fn(&Spec) -> Option<Result<Vec<Item>, String>> + Sync) -> Result<Vec<Item>, String> {
    let mut specs = installed();
    let main = main().map(|m| m.id).unwrap_or_default();
    specs.sort_by_key(|s| s.id != main);
    let (each, prio) = (&each, crate::net::prio());
    let results: Vec<Result<Vec<Item>, String>> = std::thread::scope(|sc| {
        let hs: Vec<_> = specs
            .iter()
            .map(|s| {
                sc.spawn(move || {
                    crate::net::set_prio(prio);
                    each(s)
                })
            })
            .collect();
        hs.into_iter().filter_map(|h| h.join().ok().flatten()).collect()
    });
    let mut first_err = None;
    let mut lists = vec![];
    for r in results {
        match r {
            Ok(v) if !v.is_empty() => lists.push(v),
            Ok(_) => {}
            Err(e) => {
                first_err.get_or_insert(e);
            }
        }
    }
    if lists.is_empty() {
        return Err(first_err.unwrap_or_else(|| i18n::tr("no hay fuentes instaladas: agregá una en F3 › Fuentes").into()));
    }
    Ok(mix(lists))
}

/// Una fila del inicio ("RECIÉN SALIDOS") pedida a cada fuente que la tenga, mezclada.
pub fn row_mixed(name: &str) -> Result<Vec<Item>, String> {
    from_all(|s| s.rows.iter().find(|r| r.name == name).map(|r| browse_with(s, &Query { sort: r.sort.clone(), ..Default::default() }, 0)))
}

/// "Para vos": lo más leído con tus géneros favoritos de AniList, en cada fuente que los tenga.
pub fn para_vos(genres: &[String]) -> Result<Vec<Item>, String> {
    from_all(|spec| {
        let mut known = group_options(spec, "tags");
        if known.is_empty() {
            // los géneros de algunas fuentes se piden al sitio la primera vez que se busca
            let _ = browse_with(spec, &Query::default(), 0);
            known = group_options(spec, "tags");
        }
        let include: Vec<String> = genres
            .iter()
            .filter_map(|t| known.iter().find(|(n, v)| n.eq_ignore_ascii_case(t) || v.eq_ignore_ascii_case(t) || (t.eq_ignore_ascii_case("sci-fi") && n.eq_ignore_ascii_case("sci-fi"))).map(|(_, v)| v.clone()))
            .collect();
        if include.is_empty() {
            None
        } else {
            Some(browse_with(spec, &Query { include, ..Default::default() }, 0))
        }
    })
    .map_err(|_| i18n::tr("todavía no hay géneros para elegir").into())
}

/// Las filas que tienen tus fuentes (sin repetir el nombre: "Últimos capítulos" junta las de todas).
pub fn all_rows() -> Vec<String> {
    let mut specs = installed();
    let main = main().map(|m| m.id).unwrap_or_default();
    specs.sort_by_key(|s| s.id != main);
    let mut out: Vec<String> = vec![];
    for s in &specs {
        for r in &s.rows {
            if !out.contains(&r.name) {
                out.push(r.name.clone());
            }
        }
    }
    out
}

/// Clave de lo que hay instalado (para no mezclar lo guardado si cambian las fuentes).
#[allow(dead_code)]
pub fn installed_key() -> String {
    let mut ids: Vec<String> = installed().into_iter().map(|s| s.id).collect();
    ids.sort();
    ids.join("+")
}

/// Nombre claro para una fila de la fuente (las fuentes dicen "RECIÉN SALIDOS" o "NUEVOS", que se confunden
/// con los capítulos nuevos de tu biblioteca) y una línea que explica qué hay.
pub fn row_label(name: &str) -> (&str, &str) {
    match name {
        "RECIÉN SALIDOS" => ("ÚLTIMOS CAPÍTULOS", "recién actualizados"),
        "NUEVOS" => ("SERIES NUEVAS", "recién llegadas"),
        "PARA VOS" => ("PARA VOS", "según tus géneros favoritos"),
        _ => (name, ""),
    }
}

pub fn genero_es(g: &str) -> &str {
    if crate::i18n::en() {
        return g;
    }
    match g {
        "Action" => "Acción",
        "Adventure" => "Aventura",
        "Comedy" => "Comedia",
        "Fantasy" => "Fantasía",
        "Horror" => "Terror",
        "Mystery" => "Misterio",
        "Psychological" => "Psicológico",
        "Supernatural" => "Sobrenatural",
        "Sci-Fi" => "Ciencia ficción",
        "Slice of Life" => "Vida cotidiana",
        "Sports" => "Deportes",
        "Mahou Shoujo" => "Chicas mágicas",
        "Music" => "Música",
        "Thriller" => "Suspenso",
        "Ecchi" | "Drama" | "Romance" | "Mecha" | "Hentai" => g,
        _ => g,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wc() -> Spec {
        serde_json::from_str(include_str!("../../panel-fuentes/weebcentral.json")).expect("weebcentral.json")
    }

    #[test]
    fn weebcentral_se_entiende() {
        let s = wc();
        validate(&s).unwrap();
        let u = browse_url(&s, &Query { text: "one: piece".into(), include: vec!["Action".into()], ..Default::default() }, 32);
        assert!(u.starts_with("https://weebcentral.com/search/data?text=one++piece&sort=Best+Match&order=Descending"), "{u}");
        assert!(u.contains("&included_tag=Action") && u.contains("&excluded_tag=Lolicon") && u.ends_with("&limit=32&offset=32"), "{u}");
        assert_eq!(browse_url(&s, &Query::default(), 0).contains("sort=Popularity"), true);
    }

    #[test]
    fn lee_catalogo_capitulos_y_paginas() {
        let s = wc();
        let html = r#"<article><section><a href="/series/01ABC/Marea-Lenta"><picture><source srcset="https://temp.compsci88.com/cover/small/01ABC.webp"></picture><div class="x">x</div><div>Marea Lenta</div></a></section></article>"#;
        let v = parse_browse(&s, html);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "Marea Lenta");
        assert_eq!(v[0].url, "https://weebcentral.com/series/01ABC/Marea-Lenta");
        assert_eq!(v[0].cover, "https://temp.compsci88.com/cover/normal/01ABC.webp");
        let ch = r#"<div x-data><a href="/chapters/2"><span class="flex"><span>Chapter 2</span></span><time datetime="2024-02-02"></time></a></div><div x-data><a href="/chapters/1"><span class="flex"><span>Chapter 1</span></span></a></div>"#;
        let c = parse_chapters(&s, ch);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].name, "Chapter 1");
        assert_eq!(c[1].date, "2024-02-02");
        let pg = r#"<section x-data="{ scroll: 1 }"><img src="https://x.com/manga/a/1.png"><img src="https://x.com/manga/a/2.png"></section>"#;
        assert_eq!(parse_pages(&s, pg).len(), 2);
        assert_eq!(series_id(&s, "https://weebcentral.com/series/01ABC/Marea-Lenta"), "01ABC");
        let html = r#"<section x-data="{ scrolling: true }" class="flex"><img src="https://hot.planeptune.us/manga/X/0014-001.png" alt="Page 1"><img src="https://hot.planeptune.us/manga/X/0014-002.png" alt="Page 2"></section><img src="/static/logo.png">"#;
        assert_eq!(parse_pages(&s, html).len(), 2);
        let html2 = r#"<div><img alt="Gannibal Page 1" src="https://x.y/manga/G/1.png"><img alt="Gannibal Page 2" src="https://x.y/manga/G/2.png"></div>"#;
        assert_eq!(parse_pages(&s, html2).len(), 2);
        assert_eq!(find_anilist_id(r#"<a href="https://anilist.co/manga/12345/x">"#), Some(12345));
    }

    #[test]
    fn repo_de_github() {
        assert_eq!(repo_index("https://github.com/loy/panel-fuentes"), "https://raw.githubusercontent.com/loy/panel-fuentes/HEAD/index.json");
        assert_eq!(repo_index("https://github.com/loy/panel/tree/main/fuentes"), "https://raw.githubusercontent.com/loy/panel/main/fuentes/index.json");
        assert_eq!(sibling("https://x.com/a/index.json", "wc.json"), "https://x.com/a/wc.json");
    }

    fn md() -> Spec {
        serde_json::from_str(include_str!("../../panel-fuentes/mangadex.json")).expect("mangadex.json")
    }

    #[test]
    fn mangadex_direcciones() {
        let s = md();
        validate(&s).unwrap();
        let u = browse_url(&s, &Query { text: "one piece".into(), include: vec!["391b0423-d847-456f-aff0-8b0cfc03066b".into()], ..Default::default() }, 64);
        assert!(u.starts_with("https://api.mangadex.org/manga?limit=32&offset=64&includes%5B%5D=cover_art&order%5Brelevance%5D=desc&title=one+piece&availableTranslatedLanguage%5B%5D=es-la&availableTranslatedLanguage%5B%5D=es"), "{u}");
        assert!(u.ends_with("&includedTags%5B%5D=391b0423-d847-456f-aff0-8b0cfc03066b"), "{u}");
        let pop = browse_url(&s, &Query::default(), 0);
        assert!(pop.contains("order%5BfollowedCount%5D=desc") && !pop.contains("title="), "{pop}");
        assert!(!pop.contains('{'), "quedó una variable sin llenar: {pop}");
        assert_eq!(id_from("https://mangadex.org/title/abc-123/one-piece", "/title/"), "abc-123");
    }

    #[test]
    fn mangadex_lee_la_api() {
        let s = md();
        let list = r#"{"result":"ok","data":[{"id":"m1","type":"manga","attributes":{"title":{"ja-ro":"Chainsaw Man"}},"relationships":[{"id":"a1","type":"author"},{"id":"c1","type":"cover_art","attributes":{"fileName":"tapa.jpg"}}]}],"limit":32,"offset":0,"total":1}"#;
        let v = parse_browse_json(&s, list).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "Chainsaw Man");
        assert_eq!(v[0].url, "https://mangadex.org/title/m1");
        assert_eq!(v[0].cover, "https://uploads.mangadex.org/covers/m1/tapa.jpg.512.jpg");
        let feed = r#"{"result":"ok","data":[
            {"id":"c2","attributes":{"chapter":"2","title":"","translatedLanguage":"es-la","externalUrl":null,"publishAt":"2024-01-02"}},
            {"id":"c1","attributes":{"chapter":"1","title":"Inicio","translatedLanguage":"es-la","externalUrl":null}},
            {"id":"c1b","attributes":{"chapter":"1","title":"Inicio","translatedLanguage":"es","externalUrl":null}},
            {"id":"x","attributes":{"chapter":"3","externalUrl":"https://mangaplus.shueisha.co.jp/x"}},
            {"id":"c10","attributes":{"chapter":"10","title":null}}],"limit":500,"offset":0,"total":5}"#;
        let (part, total) = parse_chapters_json(&s, feed).unwrap();
        assert_eq!(total, 5);
        let c = finish_json_chapters(&s, part);
        let names: Vec<&str> = c.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, vec!["Cap. 1 · Inicio", "Cap. 2", "Cap. 10"]);
        assert_eq!(c[0].url, "https://mangadex.org/chapter/c1");
        let home = r#"{"result":"ok","baseUrl":"https://xyz.mangadex.network","chapter":{"hash":"h1","data":["1.png","2.png"],"dataSaver":["1.jpg"]}}"#;
        assert_eq!(parse_pages_json(&s, home).unwrap(), vec!["https://xyz.mangadex.network/data/h1/1.png", "https://xyz.mangadex.network/data/h1/2.png"]);
        let tags = r#"{"data":[{"id":"t1","attributes":{"name":{"en":"Action"},"group":"genre"}},{"id":"t2","attributes":{"name":{"en":"Isekai"},"group":"theme"}}]}"#;
        let root = jroot(tags).unwrap();
        let from = s.filters.tags.as_ref().unwrap().options_from.clone().unwrap();
        let got: Vec<(String, String)> = jitems(&root, &from.item).into_iter().filter_map(|el| Some((jpick(el, &root, &from.name)?, jpick(el, &root, &from.value)?))).collect();
        assert_eq!(got, vec![("Action".to_string(), "t1".to_string())]);
        let vars = spec_vars(&s);
        let rule = vars.iter().fold(s.details.as_ref().unwrap().synopsis.clone(), |acc, (k, v)| acc.replace(&format!("{{{k}}}"), v));
        let det = jroot(r#"{"data":{"attributes":{"description":{"en":"Hello","es":"Hola"},"links":{"al":"105778"}}}}"#).unwrap();
        assert_eq!(jpick(&det, &det, &rule).as_deref(), Some("Hola"));
        assert_eq!(jpick(&det, &det, &s.details.as_ref().unwrap().anilist).as_deref(), Some("105778"));
    }

    #[test]
    fn arregla_titulos_raros() {
        let u = "https://weebcentral.com/series/01J76XYCERXE60T7FKXVCCAQ0H/Zetman";
        assert_eq!(clean_title("cover", u), "Zetman");
        assert_eq!(clean_title("  Cover ", u), "Zetman");
        assert_eq!(clean_title("Zetman cover", u), "Zetman");
        assert_eq!(clean_title("One Piece", u), "One Piece");
        assert_eq!(clean_title("", "https://weebcentral.com/series/01ABC/Kimetsu-no-Yaiba"), "Kimetsu no Yaiba");
        // MangaDex termina en un código: no se inventa nada
        assert_eq!(clean_title("cover", "https://mangadex.org/title/a96676e5-8ae2-425e-b549-7f15dd34a6d8"), "cover");
        assert_eq!(slug_title("https://weebcentral.com/series/01J76XYCERXE60T7FKXVCCAQ0H"), None);
    }
}

// ============================== probar una fuente ==============================

/// Un paso de la prueba de una fuente: si anduvo, qué se probó y qué encontró (o qué falló).
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct TestStep {
    pub ok: bool,
    pub title: String,
    pub detail: String,
}

/// Prueba una fuente (instalada o no) paso a paso, como la usaría Panel: catálogo, búsqueda, ficha,
/// capítulos y páginas. Cada paso se avisa apenas termina. Cuando algo falla, lo que mandó el sitio
/// queda en %APPDATA%\Panel\prueba_<paso>.html para ver qué selector cambiar.
#[allow(dead_code)]
pub fn test_source(spec: &Spec, step: &dyn Fn(TestStep)) {
    let say = |ok: bool, title: &str, detail: String| step(TestStep { ok, title: title.to_string(), detail });
    let dump = |name: &str, url: &str| -> String {
        let path = crate::store::Store::path().with_file_name(format!("prueba_{name}.html"));
        match get(spec, url, &BTreeMap::new()) {
            Ok(body) => {
                let _ = std::fs::write(&path, format!("<!-- {url} -->\n{body}"));
                tf!(" · lo que mandó el sitio quedó en {}", " · what the site sent is in {}", path.display())
            }
            Err(_) => String::new(),
        }
    };
    if let Err(e) = validate(spec) {
        say(false, i18n::tr("Formato"), e);
        return;
    }
    say(true, i18n::tr("Formato"), tf!("{} · {} · se entiende bien", "{} · {} · reads fine", spec.name, spec.base));
    // catálogo
    let list = match browse_with(spec, &Query::default(), 0) {
        Ok(v) if !v.is_empty() => {
            let names: Vec<String> = v.iter().take(3).map(|i| i.title.clone()).collect();
            let covers = v.iter().filter(|i| !i.cover.is_empty()).count();
            say(true, i18n::tr("Catálogo"), tf!("{} series ({} con portada) · {}", "{} series ({} with cover) · {}", v.len(), covers, names.join(" · ")));
            v
        }
        Ok(_) => {
            let d = dump("catalogo", &browse_url(spec, &Query::default(), 0));
            say(false, i18n::tr("Catálogo"), tf!("no encontré series: revisá browse.item, browse.title y browse.link{d}", "no series found: check browse.item, browse.title and browse.link{d}"));
            return;
        }
        Err(e) => {
            say(false, i18n::tr("Catálogo"), tf!("el sitio no respondió: {e}", "the site didn't respond: {e}"));
            return;
        }
    };
    // búsqueda (con la primera palabra del primer título)
    let word: String = list[0].title.split_whitespace().find(|w| w.chars().count() >= 3).unwrap_or(&list[0].title).to_string();
    let q = Query { text: word.clone(), ..Default::default() };
    match browse_with(spec, &q, 0) {
        Ok(v) if !v.is_empty() => say(true, i18n::tr("Búsqueda"), tf!("«{word}» trajo {} resultados", "«{word}» brought {} results", v.len())),
        Ok(_) => {
            let d = dump("busqueda", &browse_url(spec, &q, 0));
            say(false, i18n::tr("Búsqueda"), tf!("«{word}» no trajo nada: revisá browse.url (o browse.search_url){d}", "«{word}» brought nothing: check browse.url (or browse.search_url){d}"));
        }
        Err(e) => say(false, i18n::tr("Búsqueda"), e),
    }
    let series = &list[0];
    // ficha
    match details_with(spec, &series.url) {
        Ok(d) => {
            let mut got = vec![];
            if !d.synopsis.is_empty() {
                got.push(tf!("sinopsis de {} letras", "{} letter synopsis", d.synopsis.chars().count()));
            }
            if !d.genres.is_empty() {
                got.push(tf!("géneros: {}", "genres: {}", d.genres.join(", ")));
            }
            if got.is_empty() {
                say(false, i18n::tr("Ficha"), i18n::tr("no encontré sinopsis ni géneros (es opcional): revisá details").into());
            } else {
                say(true, i18n::tr("Ficha"), got.join(" · "));
            }
        }
        Err(e) => say(false, i18n::tr("Ficha"), tf!("{e} (es opcional)", "{e} (optional)")),
    }
    // capítulos
    let chapters = match chapters_with(spec, &series.url) {
        Ok(v) => {
            let (first, last) = (&v[0], &v[v.len() - 1]);
            say(true, i18n::tr("Capítulos"), tf!("«{}»: {} capítulos · del «{}» al «{}»", "«{}»: {} chapters · from «{}» to «{}»", series.title, v.len(), first.name, last.name));
            v
        }
        Err(e) => {
            let d = dump("capitulos", &series.url);
            say(false, i18n::tr("Capítulos"), tf!("«{}»: {e} · revisá chapters.url, chapters.item y chapters.name{d}", "«{}»: {e} · check chapters.url, chapters.item and chapters.name{d}", series.title));
            return;
        }
    };
    // páginas (del primer capítulo)
    let ch = &chapters[0];
    match pages_with(spec, &ch.url) {
        Ok(v) => say(true, i18n::tr("Páginas"), tf!("«{}»: {} páginas · la primera: {}", "«{}»: {} pages · the first: {}", ch.name, v.len(), v[0])),
        Err(e) => say(false, i18n::tr("Páginas"), tf!("«{}»: {e}", "«{}»: {e}", ch.name)),
    }
}

/// Instala una fuente desde un archivo de tu compu (para probar la que estás armando).
#[allow(dead_code)]
pub fn install_file(spec: &Spec) -> Result<(), String> {
    validate(spec)?;
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let txt = serde_json::to_string_pretty(spec).map_err(|e| e.to_string())?;
    std::fs::write(dir().join(format!("{}.json", safe_id(&spec.id))), txt).map_err(|e| e.to_string())?;
    reload();
    Ok(())
}

#[cfg(test)]
mod probar_tests {
    /// Prueba a mano contra un sitio: PANEL_PROBAR=ruta/fuente.json cargo test probar -- --ignored --nocapture
    #[test]
    #[ignore]
    fn probar() {
        let p = std::env::var("PANEL_PROBAR").expect("PANEL_PROBAR");
        let spec: super::Spec = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        super::test_source(&spec, &|s| println!("{} {} · {}", if s.ok { "✓" } else { "✗" }, s.title, s.detail));
    }
}

#[cfg(test)]
mod webtoon_tests {
    use super::*;

    const SPEC: &str = r##"{
  "id": "webtoon-canvas",
  "name": "WEBTOON CANVAS",
  "lang": "multi",
  "version": 2,
  "base": "https://www.webtoons.com",
  "hosts": ["webtoon-phinf.pstatic.net", "swebtoon-phinf.pstatic.net"],
  "delay_ms": 800,
  "headers": {
    "Referer": "https://www.webtoons.com/"
  },
  "series_path": "/canvas/",
  "nsfw": false,
  "options": [
    {
      "id": "lang",
      "name": "Idioma",
      "default": 0,
      "choices": [
        { "name": "Español", "vars": { "lang": "es" } },
        { "name": "English", "vars": { "lang": "en" } },
        { "name": "Français", "vars": { "lang": "fr" } },
        { "name": "Deutsch", "vars": { "lang": "de" } }
      ]
    }
  ],
  "browse": {
    "url": "{base}/{lang}/canvas/list?sortOrder={sort}&page={page}{filters}",
    "search_url": "{base}/{lang}/search/canvas?keyword={query}&page={page}",
    "page_size": 20,
    "item": "a.challenge_item, a._card_item",
    "title": "p.subj | strong.title",
    "link": "@href",
    "cover": "img@src"
  },
  "filters": {
    "sorts": [
      ["Populares", "MANA"],
      ["Más me gusta", "LIKEIT"],
      ["Actualizados", "UPDATE"]
    ],
    "tags": {
      "param": "genreTab",
      "default": "ALL",
      "options": [
        ["Romance", "ROMANCE"],
        ["Vida cotidiana", "SLICE_OF_LIFE"],
        ["Drama", "DRAMA"],
        ["Fantasía", "FANTASY"],
        ["Comedia", "COMEDY"],
        ["Ciencia ficción", "SF"],
        ["Terror", "HORROR"],
        ["Acción", "ACTION"],
        ["Suspenso", "THRILLER"],
        ["Conmovedor", "HEARTWARMING"],
        ["Superhéroes", "SUPER_HERO"],
        ["Histórico", "HISTORICAL"],
        ["Deportes", "SPORTS"],
        ["Informativo", "TIPTOON"],
        ["Paranormal", "SUPERNATURAL"],
        ["Historia corta", "SHORT_STORY"],
        ["Postapocalíptico", "POST_APOCALYPTIC"],
        ["Zombis", "ZOMBIES"],
        ["Escuela", "SCHOOL"],
        ["Animales", "ANIMALS"],
        ["Crimen y misterio", "CRIME_MYSTERY"],
        ["Inspirador", "INSPIRATIONAL"],
        ["Todas las edades", "ALL_AGES"],
        ["Fantasía romántica", "ROMANTIC_FANTASY"],
        ["LGBTQ+", "BL_GL"]
      ]
    }
  },
  "rows": [
    { "name": "RECIÉN SALIDOS", "sort": "UPDATE" }
  ],
  "chapters": {
    "url": "{series}",
    "item": "li._episodeItem",
    "name": "span.subj > span",
    "link": "a@href",
    "date": "span.date",
    "newest_first": true,
    "next_page": ".paginate a[aria-current=true] + a@href"
  },
  "pages": {
    "url": "{chapter}",
    "images": ["#_imageList img"],
    "attrs": ["data-url", "src"]
  },
  "details": {
    "title": "h3._challengeTitle | h1.subj",
    "synopsis": "p.summary",
    "genres": "div.info p.genre | p.genre"
  }
}"##;

    fn spec() -> Spec {
        // copia de panel-fuentes/webtoon-canvas.json
        serde_json::from_str(SPEC).unwrap()
    }

    #[test]
    fn webtoon_lista_capitulos_y_paginas() {
        let spec = spec();
        let list = r#"<div class="challenge_lst"><ul><li><a href="https://www.webtoons.com/es/canvas/te-quiero/list?title_no=690399" class="challenge_item"><span class="img_area"><img src="https://webtoon-phinf.pstatic.net/a.jpg?type=f164_164" alt="Te quiero"></span><p class="genre">Romance</p><p class="subj">Te quiero</p></a></li></ul></div>"#;
        let v = parse_browse(&spec, list);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "Te quiero");
        assert!(v[0].url.contains("title_no=690399"));
        let search = r#"<a href="https://www.webtoons.com/es/canvas/mi-dulce/list?title_no=759586" class="link _card_item"><div class="image_wrap"><img src="https://webtoon-phinf.pstatic.net/b.png"></div><div class="info_text"><strong class="title">Mi dulce, dulce amor</strong></div></a>"#;
        assert_eq!(parse_browse(&spec, search)[0].title, "Mi dulce, dulce amor");
        let eps = r##"<ul id="_listUl"><li class="_episodeItem detail_list_item"><a href="https://www.webtoons.com/es/canvas/te-quiero/ep-121/viewer?title_no=690399&amp;episode_no=199" class="detail_list_link"><span class="subj"><span>EP 121</span><em class="tx_up">NUEVO</em></span><span class="date">12 dic. 2026</span></a></li></ul>
            <div class="paginate"><a href="#" class="pg_page" aria-current="true"><span>1</span></a><a href="/es/canvas/te-quiero/list?title_no=690399&amp;page=2" class="pg_page"><span>2</span></a></div>"##;
        let ch = parse_chapters(&spec, eps);
        assert_eq!(ch.len(), 1);
        assert_eq!(ch[0].name, "EP 121");
        assert!(ch[0].url.ends_with("episode_no=199"));
        let doc = Html::parse_document(eps);
        assert_eq!(pick(doc.root_element(), &spec.chapters.next_page).as_deref(), Some("/es/canvas/te-quiero/list?title_no=690399&page=2"));
        let viewer = r#"<div id="_imageList"><img src="x" data-url="https://webtoon-phinf.pstatic.net/1.png?type=opti" class="_images"><img src="y" data-url="https://webtoon-phinf.pstatic.net/2.png?type=opti" class="_images"></div>"#;
        assert_eq!(parse_pages(&spec, viewer).len(), 2);
        // sin género elegido va genreTab=ALL (WEBTOON lo pide siempre); con uno, ese
        let u = browse_url(&spec, &Query { sort: "MANA".into(), ..Default::default() }, 0);
        assert!(u.ends_with("sortOrder=MANA&page=1&genreTab=ALL"), "{u}");
        let u = browse_url(&spec, &Query { sort: "MANA".into(), include: vec!["DRAMA".into()], ..Default::default() }, 20);
        assert!(u.ends_with("page=2&genreTab=DRAMA"), "{u}");
    }
}

#[cfg(test)]
mod webtoon_originals_tests {
    use super::*;

    // copia de panel-fuentes/webtoon-originals.json
    const SPEC: &str = r##"{
  "id": "webtoon-originals",
  "name": "WEBTOON Originals",
  "lang": "multi",
  "version": 2,
  "base": "https://www.webtoons.com",
  "hosts": ["webtoon-phinf.pstatic.net", "swebtoon-phinf.pstatic.net"],
  "delay_ms": 800,
  "headers": {
    "Referer": "https://www.webtoons.com/"
  },
  "nsfw": false,
  "options": [
    {
      "id": "lang",
      "name": "Idioma",
      "default": 0,
      "choices": [
        { "name": "Español", "vars": { "lang": "es" } },
        { "name": "English", "vars": { "lang": "en" } },
        { "name": "Français", "vars": { "lang": "fr" } },
        { "name": "Deutsch", "vars": { "lang": "de" } }
      ]
    }
  ],
  "browse": {
    "url": "{base}/{lang}/{sort_raw}",
    "tag_url": "{base}/{lang}/genres/{tag}?sortOrder=MANA",
    "search_url": "{base}/{lang}/search/originals?keyword={query}&page={page}",
    "page_size": 1000,
    "item": "a._genre_title_a, a._originals_title_a, a._ranking_title_a, a._card_item",
    "title": "strong.title",
    "link": "@href",
    "cover": "img@src"
  },
  "filters": {
    "sorts": [
      ["Populares", "ranking/originals"],
      ["En tendencia", "ranking/trending"],
      ["Salen hoy", "originals?sortOrder=MANA"],
      ["Finalizadas", "originals/complete?sortOrder=MANA"]
    ],
    "tags": {
      "param": "",
      "options": [
        ["Drama", "drama"],
        ["Fantasía", "fantasy"],
        ["Comedia", "comedy"],
        ["Acción", "action"],
        ["Vida cotidiana", "slice_of_life"],
        ["Romance", "romance"],
        ["Paranormal", "supernatural"],
        ["Conmovedor", "heartwarming"],
        ["Suspenso", "thriller"],
        ["Deportes", "sports"],
        ["Terror", "horror"],
        ["Ciencia ficción", "sf"],
        ["Superhéroes", "super_hero"],
        ["Informativo", "tiptoon"],
        ["Histórico", "historical"],
        ["Misterio", "mystery"]
      ]
    }
  },
  "rows": [
    { "name": "RECIÉN SALIDOS", "sort": "originals?sortOrder=UPDATE" }
  ],
  "chapters": {
    "url": "{series}",
    "item": "li._episodeItem",
    "name": "span.subj > span",
    "link": "a@href",
    "date": "span.date",
    "newest_first": true,
    "next_page": ".paginate a[aria-current=true] + a@href"
  },
  "pages": {
    "url": "{chapter}",
    "images": ["#_imageList img"],
    "attrs": ["data-url", "src"]
  },
  "details": {
    "title": "h1.subj | h3.subj",
    "synopsis": "p.summary",
    "genres": "h2.genre | p.genre"
  }
}"##;

    #[test]
    fn originals_direcciones_y_lista() {
        let spec: Spec = serde_json::from_str(SPEC).unwrap();
        let u = browse_url(&spec, &Query { sort: "ranking/originals".into(), ..Default::default() }, 0);
        assert_eq!(u, "https://www.webtoons.com/es/ranking/originals");
        // el género va en la dirección
        let u = browse_url(&spec, &Query { sort: "ranking/originals".into(), include: vec!["romance".into()], ..Default::default() }, 0);
        assert_eq!(u, "https://www.webtoons.com/es/genres/romance?sortOrder=MANA");
        let u = browse_url(&spec, &Query { text: "amor".into(), ..Default::default() }, 0);
        assert_eq!(u, "https://www.webtoons.com/es/search/originals?keyword=amor&page=1");
        let html = r#"<ul class="webtoon_list"><li><a href="https://www.webtoons.com/es/drama/i-dare-you/list?title_no=11205" class="link _ranking_title_a"><div class="image_wrap"><img src="https://webtoon-phinf.pstatic.net/c.jpg?type=q90"></div><div class="info_text"><strong class="title">El juego de la vergüenza</strong></div></a></li></ul>"#;
        let v = parse_browse(&spec, html);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "El juego de la vergüenza");
        assert!(v[0].url.ends_with("title_no=11205"));
    }
}

#[cfg(test)]
mod temas_tests {
    use super::*;

    #[test]
    fn extends_completa_con_el_tema_de_la_carpeta() {
        let root = std::env::temp_dir().join(format!("panel_temas_{}", std::process::id()));
        std::fs::create_dir_all(root.join("temas")).unwrap();
        std::fs::create_dir_all(root.join("fuentes")).unwrap();
        std::fs::write(
            root.join("temas/mitema.json"),
            r#"{"id":"tema","name":"Tema","version":3,"base":"https://x","delay_ms":900,"headers":{"Referer":"{base}/"},
            "browse":{"url":"{base}/b?q={query}","item":"div.s","title":"a"},"chapters":{"url":"{series}/","item":"li","name":"a"},"pages":{"url":"{chapter}","images":["img"]}}"#,
        )
        .unwrap();
        let src = r#"{"$schema":"../fuente.schema.json","id":"misitio","name":"Mi Sitio","extends":"mitema","base":"https://misitio.com","browse":{"title":"h3"}}"#;
        let file = root.join("fuentes/misitio.json");
        // desde un archivo dentro de fuentes/ (el probador)
        let txt = resolve_extends(src, &file.to_string_lossy()).unwrap();
        let spec: Spec = serde_json::from_str(&txt).unwrap();
        assert_eq!(spec.id, "misitio");
        assert_eq!(spec.base, "https://misitio.com");
        assert_eq!(spec.browse.title, "h3");
        assert_eq!(spec.browse.item, "div.s");
        assert_eq!(spec.delay_ms, 900);
        assert!(spec.extends.is_empty());
        assert_eq!(spec_headers(&spec), vec![("Referer".to_string(), "https://misitio.com/".to_string())]);
        // desde el index.json de la raíz (al instalar desde un repo)
        assert!(resolve_extends(src, &root.join("index.json").to_string_lossy()).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn paginas_desde_un_script() {
        let mut spec: Spec = serde_json::from_str(r#"{"id":"t","name":"T","base":"https://x.com","browse":{"url":"","item":"a","title":""},"chapters":{"url":"","item":"a","name":""},"pages":{"url":"{chapter}","script_after":["\"images\""]}}"#).unwrap();
        let html = r#"<script>ts_reader.run({"sources":[{"source":"S1","images":["https://x.com/1.jpg","https://x.com/2.jpg"]}]});</script>"#;
        assert_eq!(parse_pages(&spec, html), vec!["https://x.com/1.jpg", "https://x.com/2.jpg"]);
        // escondido en base64
        // "ts_reader.run({"images":["/a.jpg","/b.jpg"]})" en base64
        let b64 = "dHNfcmVhZGVyLnJ1bih7ImltYWdlcyI6WyIvYS5qcGciLCIvYi5qcGciXX0p";
        let html = format!(r#"<script src="data:text/javascript;base64,{b64}"></script>"#);
        assert_eq!(parse_pages(&spec, &html), vec!["https://x.com/a.jpg", "https://x.com/b.jpg"]);
        spec.pages.script_after.clear();
        assert!(parse_pages(&spec, &html).is_empty());
    }
}

#[cfg(test)]
mod creators_tests {
    use super::*;

    fn spec() -> Spec {
        serde_json::from_str(
            r#"{"id":"t","name":"T","base":"https://mangaplus-creators.jp",
            "browse":{"url":"{base}/titles/{sort_raw}","search_url":"{base}/keywords?q={query}","item":"div.item-recent, div.item-search","title":".title-area .title","link":".image-area img@src","link_between":["/u/title/","/"],"link_template":"{base}/titles/{id}","cover":".image-area img@src"},
            "filters":{"sorts":[["P","popular/?p=m"]]},
            "chapters":{"url":"{base}/titles/{series_id}/","id_after":"/titles/","item":"a.mod-item-series","name":".number","date":".first-update","next_page":".mod-pagination a.next@href"},
            "pages":{"url":"{chapter}","json_attr":"div[react=viewer]@data-pages","item":"pc","image":"image_url"}}"#,
        )
        .unwrap()
    }

    #[test]
    fn serie_desde_la_portada_y_busqueda_aparte() {
        let s = spec();
        let html = r#"<div class="item-recent"><div class="image-area"><a href="https://mangaplus-creators.jp/episodes/xx"><img src="https://assets.mangaplus-creators.jp/u/title/6k22/thumb_1.jpg?h=a"></a></div>
            <a class="title-area" href="https://mangaplus-creators.jp/episodes/xx"><div class="title">ANTAGONISTA</div></a></div>"#;
        let v = parse_browse(&s, html);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].url, "https://mangaplus-creators.jp/titles/6k22");
        assert_eq!(v[0].title, "ANTAGONISTA");
        assert!(browse_url(&s, &Query::default(), 0).ends_with("/titles/popular/?p=m"));
        assert!(browse_url(&s, &Query { text: "amor".into(), ..Default::default() }, 0).contains("/keywords?q=amor"));
    }

    #[test]
    fn idioma_en_la_busqueda_y_ambos() {
        let s: Spec = serde_json::from_str(
            r#"{"id":"t","name":"T","base":"https://mangaplus-creators.jp",
            "options":[{"id":"lang","name":"Idioma","default":0,"choices":[
                {"name":"Español","vars":{"lang":"es"}},{"name":"English","vars":{"lang":"en"}},
                {"name":"Ambos","vars":{"lang":"es"},"each":[{"lang":"es"},{"lang":"en"}]}]}],
            "browse":{"url":"{base}/titles/{sort_raw}&l={lang}","search_url":"{base}/keywords?q={query}&s=date&l={lang}","item":"x","title":"x","link":"x"},
            "filters":{"sorts":[["P","popular/?p=m"]]},"chapters":{"url":"{base}","item":"x","name":"x"},"pages":{"url":"{chapter}","item":"x"}}"#,
        )
        .unwrap();
        assert!(browse_url(&s, &Query { text: "amor".into(), ..Default::default() }, 0).ends_with("/keywords?q=amor&s=date&l=es"));
        assert_eq!(s.options[0].choices[2].each.len(), 2);
        let it = |u: &str| Item { title: u.into(), url: u.into(), cover: String::new() };
        let m = interleave(&[vec![it("es1"), it("es2"), it("x")], vec![it("en1"), it("x")]]);
        assert_eq!(m.iter().map(|i| i.url.as_str()).collect::<Vec<_>>(), vec!["es1", "en1", "es2", "x"]);
    }

    #[test]
    fn paginas_desde_json_en_atributo() {
        let s = spec();
        let html = r#"<div react="viewer" data-pages="{&quot;pc&quot;:[{&quot;page_no&quot;:1,&quot;image_url&quot;:&quot;https:\/\/assets.mangaplus-creators.jp\/u\/episode\/p5\/7\/s_1.jpg?h=x&quot;},{&quot;page_no&quot;:2,&quot;image_url&quot;:&quot;https:\/\/assets.mangaplus-creators.jp\/u\/episode\/p5\/7\/s_2.jpg?h=y&quot;}]}"></div>"#;
        let v = parse_pages(&s, html);
        assert_eq!(v, vec!["https://assets.mangaplus-creators.jp/u/episode/p5/7/s_1.jpg?h=x", "https://assets.mangaplus-creators.jp/u/episode/p5/7/s_2.jpg?h=y"]);
    }

    #[test]
    fn capitulos_con_numero_y_fecha() {
        let s = spec();
        let html = r#"<a class="mod-item-series" href="https://mangaplus-creators.jp/episodes/p5"><div class="number"> #001 </div><div class="first-update">2019-11-07</div></a>
            <a class="mod-item-series" href="https://mangaplus-creators.jp/episodes/q7"><div class="number">#002</div></a>"#;
        let v = parse_chapters(&s, html);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].name, "#001");
        assert_eq!(v[0].date, "2019-11-07");
        assert_eq!(v[1].url, "https://mangaplus-creators.jp/episodes/q7");
    }
}
