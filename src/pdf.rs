//! PDF de mangas/cómics: cada página suele ser una imagen escaneada. Sacamos esa imagen tal cual
//! (JPEG directo; si está comprimida con Flate, la armamos como PNG). Sin dependencias de C.
use crate::i18n::{self, tf};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

static CACHE: Mutex<Option<(PathBuf, Arc<Document>)>> = Mutex::new(None);

fn open(path: &Path) -> Result<Arc<Document>, String> {
    let mut c = CACHE.lock().map_err(|_| i18n::tr("pdf ocupado"))?;
    if let Some((p, d)) = c.as_ref() {
        if p == path {
            return Ok(d.clone());
        }
    }
    let doc = Arc::new(Document::load(path).map_err(|e| tf!("no pude abrir el PDF: {e}", "couldn't open the PDF: {e}"))?);
    if doc.is_encrypted() {
        return Err(i18n::tr("el PDF tiene contraseña").into());
    }
    *c = Some((path.to_path_buf(), doc.clone()));
    Ok(doc)
}

pub fn page_count(path: &Path) -> Result<usize, String> {
    Ok(open(path)?.get_pages().len())
}

/// Recursos de la página (pueden venir heredados del padre).
fn resources<'a>(doc: &'a Document, mut dict: &'a Dictionary) -> Option<&'a Dictionary> {
    for _ in 0..20 {
        if let Ok(r) = dict.get(b"Resources") {
            return deref(doc, r).and_then(|o| o.as_dict().ok());
        }
        dict = deref(doc, dict.get(b"Parent").ok()?)?.as_dict().ok()?;
    }
    None
}

fn deref<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    match o {
        Object::Reference(id) => doc.get_object(*id).ok(),
        x => Some(x),
    }
}

/// Junta las imágenes de un diccionario de recursos (entra en formularios anidados).
fn collect(doc: &Document, res: &Dictionary, out: &mut Vec<ObjectId>, depth: u8) {
    let Some(xo) = res.get(b"XObject").ok().and_then(|o| deref(doc, o)).and_then(|o| o.as_dict().ok()) else { return };
    for (_, v) in xo.iter() {
        let Ok(id) = v.as_reference() else { continue };
        let Ok(st) = doc.get_object(id).and_then(|o| o.as_stream()) else { continue };
        match st.dict.get(b"Subtype").and_then(|s| s.as_name()) {
            Ok(b"Image") => out.push(id),
            Ok(b"Form") if depth < 4 => {
                if let Some(r) = st.dict.get(b"Resources").ok().and_then(|o| deref(doc, o)).and_then(|o| o.as_dict().ok()) {
                    collect(doc, r, out, depth + 1);
                }
            }
            _ => {}
        }
    }
}

fn int(doc: &Document, d: &Dictionary, k: &[u8]) -> i64 {
    d.get(k).ok().and_then(|o| deref(doc, o)).and_then(|o| o.as_i64().ok()).unwrap_or(0)
}

fn filters(doc: &Document, d: &Dictionary) -> Vec<String> {
    match d.get(b"Filter").ok().and_then(|o| deref(doc, o)) {
        Some(Object::Name(n)) => vec![String::from_utf8_lossy(n).into()],
        Some(Object::Array(a)) => a.iter().filter_map(|o| o.as_name().ok()).map(|n| String::from_utf8_lossy(n).into()).collect(),
        _ => vec![],
    }
}

/// Cantidad de canales del espacio de color.
fn channels(doc: &Document, d: &Dictionary) -> Result<usize, String> {
    let cs = d.get(b"ColorSpace").ok().and_then(|o| deref(doc, o));
    match cs {
        None => Ok(1),
        Some(Object::Name(n)) => match n.as_slice() {
            b"DeviceRGB" | b"CalRGB" => Ok(3),
            b"DeviceGray" | b"CalGray" => Ok(1),
            b"DeviceCMYK" => Ok(4),
            other => Err(tf!("espacio de color {}", "color space {}", String::from_utf8_lossy(other))),
        },
        Some(Object::Array(a)) => match a.first().and_then(|o| o.as_name().ok()) {
            Some(b"ICCBased") => {
                let st = a.get(1).and_then(|o| deref(doc, o)).and_then(|o| o.as_stream().ok()).ok_or(i18n::tr("ICC raro"))?;
                Ok(int(doc, &st.dict, b"N").max(1) as usize)
            }
            Some(b"CalRGB") => Ok(3),
            Some(b"CalGray") => Ok(1),
            Some(other) => Err(tf!("espacio de color {}", "color space {}", String::from_utf8_lossy(other))),
            None => Err(i18n::tr("espacio de color vacío").into()),
        },
        _ => Ok(1),
    }
}

/// Imagen de la página `index` (0 = primera) como bytes que entiende el decodificador de imágenes.
pub fn page_image(path: &Path, index: usize) -> Result<Vec<u8>, String> {
    let doc = open(path)?;
    let pages = doc.get_pages();
    let pid = *pages.values().nth(index).ok_or(i18n::tr("página fuera del PDF"))?;
    let page = doc.get_dictionary(pid).map_err(|e| e.to_string())?;
    let mut ids = vec![];
    if let Some(r) = resources(&doc, page) {
        collect(&doc, r, &mut ids, 0);
    }
    // la imagen más grande de la página es la página escaneada
    let best = ids
        .into_iter()
        .filter_map(|id| doc.get_object(id).ok().and_then(|o| o.as_stream().ok()).map(|s| (id, s)))
        .max_by_key(|(_, s)| int(&doc, &s.dict, b"Width") * int(&doc, &s.dict, b"Height"))
        .ok_or(i18n::tr("esta página no tiene imagen (¿es un PDF de texto?)"))?;
    let st = best.1;
    let f = filters(&doc, &st.dict);
    let last = f.last().map(|s| s.as_str()).unwrap_or("");
    match last {
        "DCTDecode" if f.len() == 1 => return Ok(st.content.clone()),
        "DCTDecode" => {
            // Flate + DCT: sacamos la capa de Flate y queda el JPEG
            let mut s2 = st.clone();
            s2.dict.set("Filter", Object::Name(b"FlateDecode".to_vec()));
            return s2.decompressed_content().map_err(|e| e.to_string());
        }
        "JPXDecode" => return Err(i18n::tr("JPEG 2000 todavía no").into()),
        "JBIG2Decode" | "CCITTFaxDecode" => return Err(i18n::tr("este PDF usa compresión de fax (blanco y negro) que todavía no leo").into()),
        _ => {}
    }
    let w = int(&doc, &st.dict, b"Width") as u32;
    let h = int(&doc, &st.dict, b"Height") as u32;
    let bpc = int(&doc, &st.dict, b"BitsPerComponent").max(1) as usize;
    let data = if f.is_empty() { st.content.clone() } else { st.decompressed_content().map_err(|e| e.to_string())? };
    let mask = st.dict.get(b"ImageMask").and_then(|o| o.as_bool()).unwrap_or(false);
    let ch = if mask { 1 } else { channels(&doc, &st.dict)? };
    let invert = st
        .dict
        .get(b"Decode")
        .ok()
        .and_then(|o| o.as_array().ok())
        .and_then(|a| a.first())
        .and_then(|o| o.as_float().ok())
        .is_some_and(|v| v >= 1.0);
    let row_bytes = (w as usize * ch * bpc).div_ceil(8);
    let mut rgb = image::RgbImage::new(w, h);
    for y in 0..h as usize {
        let row = data.get(y * row_bytes..(y + 1) * row_bytes).ok_or(i18n::tr("imagen cortada"))?;
        for x in 0..w as usize {
            let sample = |c: usize| -> u8 {
                let i = x * ch + c;
                let v = match bpc {
                    8 => row[i],
                    16 => row[i * 2],
                    b => {
                        let bit = i * b;
                        let byte = row[bit / 8];
                        let shift = 8 - b - (bit % 8);
                        let max = (1u16 << b) - 1;
                        (((byte >> shift) as u16 & max) * 255 / max) as u8
                    }
                };
                if invert { 255 - v } else { v }
            };
            let px = match ch {
                1 => {
                    let g = sample(0);
                    [g, g, g]
                }
                3 => [sample(0), sample(1), sample(2)],
                4 => {
                    let (c, m, yy, k) = (sample(0) as u16, sample(1) as u16, sample(2) as u16, sample(3) as u16);
                    [((255 - c) * (255 - k) / 255) as u8, ((255 - m) * (255 - k) / 255) as u8, ((255 - yy) * (255 - k) / 255) as u8]
                }
                _ => [sample(0); 3],
            };
            rgb.put_pixel(x as u32, y as u32, image::Rgb(px));
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    rgb.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use lopdf::{dictionary, Document, Object, Stream};

    /// Arma un PDF de 2 páginas: una con JPEG y otra con imagen gris sin comprimir.
    pub fn sample(path: &std::path::Path) {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut jpg = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(4, 6, image::Rgb([200, 30, 30])).write_to(&mut jpg, image::ImageFormat::Jpeg).unwrap();
        let img1 = doc.add_object(Stream::new(dictionary! {"Type"=>"XObject","Subtype"=>"Image","Width"=>4,"Height"=>6,"ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8,"Filter"=>"DCTDecode"}, jpg.into_inner()));
        let img2 = doc.add_object(Stream::new(dictionary! {"Type"=>"XObject","Subtype"=>"Image","Width"=>3,"Height"=>2,"ColorSpace"=>"DeviceGray","BitsPerComponent"=>8}, vec![0, 128, 255, 255, 128, 0]));
        let mut kids = vec![];
        for img in [img1, img2] {
            let res = doc.add_object(dictionary! {"XObject" => dictionary!{"Im0" => img}});
            let content = doc.add_object(Stream::new(dictionary! {}, b"q 100 0 0 100 0 0 cm /Im0 Do Q".to_vec()));
            let page = doc.add_object(dictionary! {"Type"=>"Page","Parent"=>pages_id,"Contents"=>content,"Resources"=>res,"MediaBox"=>vec![0.into(),0.into(),100.into(),100.into()]});
            kids.push(Object::Reference(page));
        }
        doc.objects.insert(pages_id, Object::Dictionary(dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>2}));
        let cat = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages_id});
        doc.trailer.set("Root", cat);
        doc.save(path).unwrap();
    }

    #[test]
    fn pdf_pages() {
        let p = std::env::temp_dir().join("panel_test.pdf");
        sample(&p);
        assert_eq!(super::page_count(&p).unwrap(), 2);
        let a = image::load_from_memory(&super::page_image(&p, 0).unwrap()).unwrap();
        assert_eq!((a.width(), a.height()), (4, 6));
        let b = image::load_from_memory(&super::page_image(&p, 1).unwrap()).unwrap().to_rgb8();
        assert_eq!(b.get_pixel(1, 0).0, [128, 128, 128]);
    }
}
