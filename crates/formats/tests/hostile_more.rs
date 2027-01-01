//! Малі PDF і SVG, які замовляють гігабайти пам'яті або години роботи: нестачу пам'яті catch_unwind не ловить.
use flate2::{Compression, write::ZlibEncoder};
use rizak_formats::{Import, read_pdf, read_svg};
use std::{io::Write, time::Instant};

const LINE: &[u8] = b"0 0 m 9 9 l S ";
const BOMB: &str = "завеликого";

/// Запускає тест окремим процесом із межею пам'яті: інакше нестача пам'яті вбила б і решту тестів.
fn alone(name: &str, job: impl FnOnce()) {
    if std::env::var_os("RIZAK_HOSTILE").is_some() {
        return job();
    }
    let limit = if cfg!(target_os = "linux") { "ulimit -v 4000000; ulimit -c 0; " } else { "" };
    let mut cmd = std::process::Command::new(if cfg!(unix) { "sh".into() } else { std::env::current_exe().unwrap() });
    if cfg!(unix) {
        cmd.arg("-c").arg(format!("{limit}exec \"$0\" \"$@\"")).arg(std::env::current_exe().unwrap());
    }
    let start = Instant::now();
    let out = cmd.args(["--exact", name, "--nocapture"]).env("RIZAK_HOSTILE", "1").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{}: {text}", out.status);
    assert!(start.elapsed().as_secs() < 60, "надто довго ({:?}): {text}", start.elapsed());
}

fn zip(data: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(vec![], Compression::fast());
    z.write_all(data).unwrap();
    z.finish().unwrap()
}
fn stream(extra: &str, data: &[u8]) -> Vec<u8> {
    [format!("<< {extra} /Length {} >>\nstream\n", data.len()).as_bytes(), data, b"\nendstream"].concat()
}
/// Об'єкти 1, 2, 3… за порядком; xref — номер об'єкта, який сам є таблицею об'єктів.
fn file(objects: &[Vec<u8>], xref: Option<usize>) -> Vec<u8> {
    let (mut b, mut at) = (b"%PDF-1.7\n".to_vec(), vec![]);
    for (i, o) in objects.iter().enumerate() {
        at.push(b.len());
        b.extend([format!("{} 0 obj\n", i + 1).as_bytes(), o, b"\nendobj\n"].concat());
    }
    let start = xref.map_or(b.len(), |n| at[n - 1]);
    if xref.is_none() {
        let rows: String = at.iter().map(|at| format!("{at:010} 00000 n \n")).collect();
        let n = at.len() + 1;
        b.extend(format!("xref\n0 {n}\n0000000000 65535 f \n{rows}trailer\n<< /Size {n} /Root 1 0 R >>\n").bytes());
    }
    b.extend(format!("startxref\n{start}\n%%EOF").bytes());
    b
}
/// Сторінка з вмістом; more — об'єкти з номера 5.
fn page(content: Vec<u8>, resources: &str, more: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let head = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << {resources} >> >>"),
    ];
    [head.map(String::into_bytes).to_vec(), vec![content], more].concat()
}
fn read(name: &str, bytes: Vec<u8>) -> Result<Import, String> {
    let (start, size) = (Instant::now(), bytes.len());
    let r = read_pdf(bytes);
    println!("{name}: {size} Б, {:?}, {:?}", start.elapsed(), r.as_ref().map(|i| i.doc.objects.len()));
    r
}

/// Таблиця об'єктів на сотні мільйонів рядків стискається до сотень кілобайтів.
#[test]
fn pdf_object_table_is_bounded() {
    alone("pdf_object_table_is_bounded", || {
        let table = stream("/Type /XRef /W [1 0 0] /Root 1 0 R /Filter /FlateDecode", &zip(&vec![0; 200 << 20]));
        let i = read("таблиця", file(&page(stream("", LINE), "", vec![table]), Some(5))).unwrap();
        assert_eq!(i.doc.objects.len(), 1, "об'єкти знайдено без таблиці");
    });
}

/// RunLength дає до 64 байтів з одного, а стискається сам чудово.
#[test]
fn pdf_run_length_is_bounded() {
    alone("pdf_run_length_is_bounded", || {
        let data = zip(&[129, b' '].repeat(50 << 20));
        let e = read("повтори", file(&page(stream("/Filter [/FlateDecode /RunLengthDecode]", &data), "", vec![]), None)).unwrap_err();
        assert!(e.contains(BOMB), "{e}");
        let data = zip(&vec![b'z'; 200 << 20]);
        let e = read("ascii85", file(&page(stream("/Filter [/FlateDecode /ASCII85Decode]", &data), "", vec![]), None)).unwrap_err();
        assert!(e.contains(BOMB), "{e}");
    });
}

/// Потоки, що лежать один в одному: кожен — майже весь файл, і кожну копію програма пам'ятає.
#[test]
fn pdf_overlapping_streams_are_counted() {
    alone("pdf_overlapping_streams_are_counted", || {
        let n = 600;
        for filter in ["", "/Filter /Crypt", "/Filter /ASCII85Decode"] {
            let spaces: String = (0..n).map(|i| format!("/C{i} [/Indexed /DeviceGray 1 {} 0 R] ", i + 5)).collect();
            let calls: String = (0..n).map(|i| format!("/C{i} cs ")).collect();
            let mut nested = vec![b'!'; 10 << 20];
            let mut heads = vec![];
            for i in (0..n).rev() {
                let size: usize = nested.len() + heads.iter().map(Vec::len).sum::<usize>();
                heads.push(format!("{} 0 obj << {filter} /Length {size} >> stream\n", i + 5).into_bytes());
            }
            heads.reverse();
            nested.splice(0..0, heads.concat());
            let mut b = file(&page(stream("", &[calls.as_bytes(), LINE].concat()), &format!("/ColorSpace << {spaces} >>"), vec![]), None);
            b.truncate(b.windows(5).rposition(|w| w == b"\nxref").unwrap() + 1);
            b.extend([&nested[..], b"\nendstream endobj trailer << /Root 1 0 R >>"].concat());
            assert_eq!(read(filter, b).unwrap().doc.objects.len(), 1);
        }
    });
}

/// Прямокутники одного контуру: межа точок діяла лише для ліній і кривих.
#[test]
fn pdf_rectangles_are_bounded() {
    alone("pdf_rectangles_are_bounded", || {
        let data = zip(&b"1 1 1 1re\n".repeat(20 << 20));
        let i = read("прямокутники", file(&page(stream("/Filter /FlateDecode", &data), "", vec![]), None)).unwrap();
        assert!(i.report.items.iter().any(|i| i.text.contains("завелике")));
    });
}

/// Кожен вузол дерева сторінок веде до того самого списку з усіма вузлами.
#[test]
fn pdf_page_tree_is_bounded() {
    alone("pdf_page_tree_is_bounded", || {
        let n = 20_000;
        let refs: String = (0..n).map(|i| format!("{} 0 R ", i + 4)).collect();
        let head = ["<< /Type /Catalog /Pages 2 0 R >>".to_owned(), "<< /Kids 3 0 R >>".to_owned(), format!("[{refs}]")];
        let nodes = (0..n).map(|_| b"<< /Kids 3 0 R >>".to_vec());
        let e = read("дерево", file(&head.map(String::into_bytes).into_iter().chain(nodes).collect::<Vec<_>>(), None)).unwrap_err();
        assert!(e.contains(BOMB), "{e}");
    });
}

/// Форма з матрицею на мільйон чисел, яку малюють сто тисяч разів.
#[test]
fn pdf_form_matrix_is_read_once() {
    alone("pdf_form_matrix_is_read_once", || {
        let form = |body: &str| stream("/Subtype /Form /Matrix 7 0 R /Resources << /XObject << /B 6 0 R >> >>", body.as_bytes());
        let matrix = format!("[{}]", "1 ".repeat(1_000_000)).into_bytes();
        let more = vec![form(&"/B Do ".repeat(300)), form(" "), matrix];
        let i = read("матриця", file(&page(stream("", &[&b"/A Do ".repeat(300)[..], LINE].concat()), "/XObject << /A 5 0 R >>", more), None)).unwrap();
        assert_eq!(i.doc.objects.len(), 1);
    });
}

/// Тисячі властивостей одного елемента бібліотека порівнює кожну з кожною.
#[test]
fn svg_attributes_are_bounded() {
    let file = |n: usize| {
        let all: String = (0..n).map(|i| format!("a{i}='' ")).collect();
        read_svg(format!(r#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0h9" {all}/></svg>"#).into_bytes())
    };
    assert_eq!(file(1000).unwrap().doc.objects.len(), 1);
    // «>» у значенні — не кінець тега: решту властивостей теж рахуємо
    let hidden: String = (0..3000).map(|i| format!("a{i}='' ")).collect();
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg"><path id=">" d="M0 0h9" {hidden}/></svg>"#);
    assert!(read_svg(svg.into_bytes()).unwrap_err().contains("властивостей"));
    let quoted = r#"<svg xmlns="http://www.w3.org/2000/svg"><path id="a=b=c>d" d="M0 0h9"/></svg>"#;
    assert_eq!(read_svg(quoted.as_bytes().to_vec()).unwrap().doc.objects.len(), 1);
    let start = Instant::now();
    assert!(file(1_000_000).unwrap_err().contains("властивостей"));
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

/// Пошук лапок чи знака «=» до кінця файла з кожного місця — це години на кілька мегабайтів.
#[test]
fn svg_prefixes_are_scanned_once() {
    alone("svg_prefixes_are_scanned_once", || {
        for (name, flood) in [("сутності", "<!ENTITY".repeat(1_000_000)), ("простори назв", "xmlns:".repeat(1_000_000))] {
            let start = Instant::now();
            let _ = read_svg(format!(r#"<svg xmlns="http://www.w3.org/2000/svg"><!--{flood}--></svg>"#).into_bytes());
            println!("{name}: {:?}", start.elapsed());
        }
    });
}
