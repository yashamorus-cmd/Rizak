//! Англійські тексти: (український текст із коду, переклад).
pub const EN: &[(&str, &str)] = &[
    ("Запис креслення завеликий.", "The saved drawing is too large."),
    ("Запис креслення зіпсовано: це не текст.", "The saved drawing is damaged: it is not text."),
    ("Запис креслення зіпсовано: рядок {}.", "The saved drawing is damaged: line {}."),
    ("Запис креслення зіпсовано: кінець файла не на місці.", "The saved drawing is damaged: the end of the file is in the wrong place."),
    ("Запис створила новіша версія Rizak. Оновіть програму.", "This copy was made by a newer version of Rizak. Update the program."),
    ("Це не запис креслення Rizak.", "This is not a Rizak drawing copy."),
    // спільне для кількох форматів
    ("Файл пошкоджено: його не вдалося розібрати.", "The file is damaged and could not be read."),
    ("Інші зауваження: їх забагато, щоб показати кожне", "Other notes: too many to show each one"),
    ("Креслення завелике: прочитано лише першу частину, решту пропущено", "The drawing is too large: only the first part was read, the rest was skipped"),
    ("Шар", "Layer"),
    ("Шар приховано у файлі: він прочитаний, але не показаний", "The layer is hidden in the file: it was read but is not shown"),
    ("Невидима фігура: немає ні обведення, ні заливки", "Invisible shape: it has neither stroke nor fill"),
    ("Фігуру стиснуто перетворенням у лінію або точку", "The shape is collapsed to a line or a point by its transform"),
    ("Зіпсований контур", "Damaged contour"),
    ("Порожня фігура", "Empty shape"),
    ("Власний колір об'єктів не збережено: показано колір шару", "The objects' own color was not kept: the layer color is shown"),
    ("Заливка без обведення: взято її контур", "Fill without a stroke: its outline was taken"),
    ("Заливку не перенесено: лишився контур", "The fill was not imported: only the outline remains"),
    ("Градієнт або візерунок не перенесено", "A gradient or pattern was not imported"),
    ("Товщину ліній не враховано: взято середину лінії", "Line width was ignored: the center of the line was taken"),
    ("Об'єкт {} належить до шару, якого немає в документі.", "Object {} belongs to a layer that is not in the document."),
    ("Об'єкт {} на шарі «{}»: {}.", "Object {} on layer “{}”: {}."),
    ("Об'єкт {} на шарі «{}»: зіпсовані координати або розміри, зберегти його неможливо.", "Object {} on layer “{}”: damaged coordinates or sizes, it cannot be saved."),
    // any
    ("Шар «{}» у файлі називається «{}»", "Layer “{}” is named “{}” in the file"),
    ("{} — шар «{}»: {}", "{} — layer “{}”: {}"),
    ("Сховані шари не записано, щоб плотер їх не вирізав: {}", "Hidden layers were not written, so that the plotter does not cut them: {}"),
    ("Дуги й криві записано короткими відрізками з точністю {} мм: {}", "Arcs and curves were written as short segments with a tolerance of {} mm: {}"),
    ("У PDF Rizak не записує. Збережіть як DXF.", "Rizak does not write PDF. Save as DXF instead."),
    // dxf
    ("У файлі не вказано одиниці виміру.", "The file does not specify its units."),
    ("У файлі вказано «{}», але тоді креслення має незвичний розмір: {}.", "The file says “{}”, but that gives the drawing an unusual size: {}."),
    ("{} м", "{} m"),
    ("{} мм", "{} mm"),
    ("Не вдалося прочитати DXF: {}", "Could not read the DXF: {}"),
    ("Текст", "Text"),
    ("Штрихування", "Hatch"),
    ("Розміри й виноски", "Dimensions and leaders"),
    ("Точка", "Point"),
    ("Залита фігура", "Filled shape"),
    ("Зображення", "Image"),
    ("Вікно аркуша", "Viewport"),
    ("Нескінченна лінія", "Infinite line"),
    ("Тривимірний об'єкт", "3D object"),
    ("Об'єкт з аркуша друку, а не з моделі", "An object from a print layout, not from the model"),
    ("Зауваження читача DXF: {}", "DXF reader note: {}"),
    ("Кольорів забагато: решту показано кольором шару", "Too many colors: the rest are shown in the layer color"),
    ("Лінії різних кольорів розкладено по окремих шарах", "Lines of different colors were split into separate layers"),
    ("Креслення завелике: прочитано лише його початок, решту пропущено", "The drawing is too large: only its beginning was read, the rest was skipped"),
    ("Прихований об'єкт", "Hidden object"),
    ("Блок «{}» не знайдено у файлі", "Block “{}” was not found in the file"),
    ("Блок «{}» лежить в іншому файлі", "Block “{}” is in another file"),
    ("Блок «{}» містить сам себе", "Block “{}” contains itself"),
    ("Блок «{}» нахилено в просторі: показано вигляд згори", "Block “{}” is tilted in space: the top view is shown"),
    ("Товсту ламану замінено на її середню лінію", "A wide polyline was replaced with its center line"),
    ("{}: зіпсовані координати", "{}: damaged coordinates"),
    ("Об'єкт нахилено в просторі: показано вигляд згори", "The object is tilted in space: the top view is shown"),
    ("Криву записано лише точками: форму між ними відновлено", "The curve is stored only as points: its shape between them was reconstructed"),
    // pdf
    ("Дані у файлі розпаковуються до завеликого розміру: так роблять шкідливі файли.", "The data in the file unpacks to an excessive size: malicious files do this."),
    ("У файлі немає сторінки {}: усього сторінок {}.", "The file has no page {}: total pages {}."),
    ("У файлі немає жодної сторінки: його обрізано або пошкоджено.", "The file has no pages: it is cut short or damaged."),
    (
        "Це PostScript (старий файл Illustrator або EPS), його Rizak не читає. Відкрийте файл в Illustrator і збережіть з позначкою «Створити файл, сумісний із PDF» або експортуйте в PDF чи SVG.",
        "This is PostScript (an old Illustrator file or EPS), which Rizak does not read. Open the file in Illustrator and save it with “Create PDF Compatible File” checked, or export it to PDF or SVG.",
    ),
    ("Це не PDF: у файлі немає заголовка %PDF.", "This is not a PDF: the file has no %PDF header."),
    ("Файл завеликий: понад {} МБ.", "The file is too large: over {} MB."),
    (
        "Файл захищено шифруванням: Rizak такі не читає. Збережіть копію без пароля й обмежень і відкрийте її.",
        "The file is encrypted, and Rizak does not read such files. Save a copy without a password or restrictions and open that.",
    ),
    ("немає вмісту", "there is no content"),
    ("дані стиснено способом {}, якого Rizak не знає", "the data is compressed with {}, which Rizak does not support"),
    ("дані сторінки пошкоджено", "the page data is damaged"),
    ("У файлі немає розміру сторінки: взято аркуш Letter", "The file has no page size: Letter was used"),
    ("Сторінок у файлі: {}. Прочитано лише сторінку {}", "Pages in the file: {}. Only page {} was read"),
    ("Примітка або поле форми (annotation)", "Annotation or form field"),
    ("Частину даних пошкоджено: прочитано лише те, що вціліло", "Some of the data is damaged: only the intact part was read"),
    ("Файл пошкоджено: його склад відновлено, перевірте, чи все на місці", "The file is damaged: its structure was rebuilt, check that nothing is missing"),
    (
        "Файл Illustrator може бути збережений без вмісту PDF: відкрийте його в Illustrator і збережіть з позначкою «Створити файл, сумісний із PDF»",
        "The Illustrator file may have been saved without PDF content: open it in Illustrator and save it with “Create PDF Compatible File” checked",
    ),
    ("Вміст сторінки не прочитано: {}", "The page content was not read: {}"),
    ("Особливу фарбу показано відтінком сірого", "A spot color is shown as a shade of gray"),
    ("Області відсікання (W) не застосовано: фігури взято цілими", "Clipping areas (W) were not applied: shapes were taken whole"),
    ("Зіпсовані координати", "Damaged coordinates"),
    ("Контур зіпсовано: пропущено команди, яких не вдалося зрозуміти", "The contour is damaged: commands that could not be understood were skipped"),
    ("Пунктир став суцільною лінією", "A dashed line became solid"),
    ("Вміст сторінки пошкоджено: прочитано лише частину до помилки", "The page content is damaged: only the part before the error was read"),
    ("Зіпсоване перетворення (cm): частина фігур може стояти не на місці", "Damaged transform (cm): some shapes may be out of place"),
    ("Градієнт (sh)", "Gradient (sh)"),
    ("Зображення: растрові картинки не переносяться", "Image: raster pictures are not imported"),
    ("Невідома команда у вмісті сторінки ({}): її пропущено", "Unknown command in the page content ({}): it was skipped"),
    ("Незакінчений контур наприкінці вмісту", "Unfinished contour at the end of the content"),
    ("Маску прозорості не враховано: фігури взято цілими", "A transparency mask was ignored: shapes were taken whole"),
    ("Вкладена форма, якої немає у файлі", "A nested form that is not in the file"),
    ("Вбудований вміст невідомого виду (XObject)", "Embedded content of an unknown kind (XObject)"),
    ("Вкладена форма, що містить сама себе", "A nested form that contains itself"),
    ("Форми вкладено глибше ніж на {} рівнів", "Forms are nested more than {} levels deep"),
    ("Вкладену форму не прочитано: {}", "A nested form was not read: {}"),
    (
        "Текст: PDF не містить його контурів, тож перед експортом перетворіть текст на криві",
        "Text: the PDF does not contain its outlines, so convert text to curves before exporting",
    ),
    // plt
    ("Текст (LB)", "Text (LB)"),
    ("Це не схоже на файл PLT (HPGL): у ньому немає жодної команди.", "This does not look like a PLT (HPGL) file: it has no commands."),
    ("Команди із зіпсованими числами пропущено", "Commands with damaged numbers were skipped"),
    ("Креслення завелике: частину точок пропущено", "The drawing is too large: some points were skipped"),
    ("Масштаб у файлі (SC) залежить від плотера: розмір треба вказати самому", "The scale in the file (SC) depends on the plotter: you need to set the size yourself"),
    ("Перо {}", "Pen {}"),
    ("Креслення завелике: решту пропущено", "The drawing is too large: the rest was skipped"),
    ("Об'єкт із зіпсованими розмірами", "Object with damaged sizes"),
    ("Лінії без пера (SP0): плотер їх не малює", "Lines without a pen (SP0): the plotter does not draw them"),
    ("Різний масштаб по осях: дуги можуть бути неточні", "Different scale on each axis: arcs may be inaccurate"),
    ("Залитий прямокутник замінено контуром", "A filled rectangle was replaced with its outline"),
    ("Залитий багатокутник замінено контуром", "A filled polygon was replaced with its outline"),
    ("Поворот аркуша (RO) не враховано", "Sheet rotation (RO) was ignored"),
    ("Пунктирні лінії стали суцільними", "Dashed lines became solid"),
    ("Сектор (EW, WG)", "Sector (EW, WG)"),
    ("Невідома команда «{}»", "Unknown command “{}”"),
    ("Допуск має бути більший за нуль.", "The tolerance must be greater than zero."),
    ("Об'єкт на шарі «{}» має зіпсовані розміри, зберегти його неможливо.", "An object on layer “{}” has damaged sizes and cannot be saved."),
    ("Креслення завелике для PLT: найбільший розмір — близько 26 кілометрів.", "The drawing is too large for PLT: the largest size is about 26 kilometers."),
    ("Креслення завелике для PLT: файл був би більший за 500 МБ.", "The drawing is too large for PLT: the file would be over 500 MB."),
    // save
    ("зіпсовані координати або розміри, зберегти його неможливо", "damaged coordinates or sizes, it cannot be saved"),
    ("Не вдалося записати DXF: {}", "Could not write the DXF: {}"),
    ("Шар «{}»: {}", "Layer “{}”: {}"),
    ("крива має забагато вузлів для DXF (понад 32767), розділіть її", "the curve has too many knots for DXF (over 32767), split it"),
    ("Не вдалося зберегти «{}»: {}", "Could not save “{}”: {}"),
    ("посилання вказують одне на одне", "the links point to each other"),
    ("це не файл", "this is not a file"),
    // svg
    ("Не вдалося прочитати SVG: {}", "Could not read the SVG: {}"),
    ("Це не SVG: у файлі немає елемента svg.", "This is not an SVG: the file has no svg element."),
    ("Файл не в кодуванні UTF-8: назви шарів можуть бути зіпсовані", "The file is not in UTF-8: layer names may be garbled"),
    ("Це стиснений SVG (svgz): спершу розпакуйте його або збережіть як звичайний SVG.", "This is a compressed SVG (svgz): unpack it first or save it as a plain SVG."),
    (
        "Файл містить вкладені сутності XML: так роблять шкідливі файли, тому його не відкрито.",
        "The file contains nested XML entities: malicious files do this, so it was not opened.",
    ),
    ("Сутності XML роздувають файл до завеликого розміру, тому його не відкрито.", "XML entities inflate the file to an excessive size, so it was not opened."),
    ("Файл містить забагато просторів назв XML, тому його не відкрито.", "The file contains too many XML namespaces, so it was not opened."),
    (
        "Файл містить елемент із тисячами властивостей: так роблять шкідливі файли, тому його не відкрито.",
        "The file contains an element with thousands of attributes: malicious files do this, so it was not opened.",
    ),
    ("Складні правила CSS не враховано: кольори й видимість можуть відрізнятися", "Complex CSS rules were ignored: colors and visibility may differ"),
    ("Зіпсований viewBox: масштаб невідомий", "Damaged viewBox: the scale is unknown"),
    (
        "Розмір аркуша вказано без одиниць. За правилами SVG це пікселі (1/96 дюйма, 0,2646 мм), але програми часто мають на увазі інше",
        "The sheet size has no units. By the SVG rules these are pixels (1/96 inch, 0.2646 mm), but programs often mean something else",
    ),
    (
        "Файл з Adobe Illustrator: там піксель — 1/72 дюйма, а не 1/96, тож справжній розмір може бути в 1,333 раза більший",
        "A file from Adobe Illustrator: a pixel there is 1/72 inch, not 1/96, so the real size may be 1.333 times larger",
    ),
    ("Групи вкладено глибше ніж на {} рівнів", "Groups are nested more than {} levels deep"),
    ("Зіпсоване перетворення (transform): місце фігури невідоме", "Damaged transform: the position of the shape is unknown"),
    ("Прихований об'єкт (display:none)", "Hidden object (display:none)"),
    ("Обрізання (clipPath) не враховано: фігури взято цілими", "Clipping (clipPath) was ignored: shapes were taken whole"),
    ("Маску (mask) не враховано: фігури взято цілими", "A mask was ignored: shapes were taken whole"),
    ("Фільтр (filter) не враховано", "A filter was ignored"),
    ("Перетворення, записане в CSS, не враховано: фігура може стояти не на місці", "A transform set in CSS was ignored: the shape may be out of place"),
    ("Стрілки й позначки (marker) не перенесено", "Arrowheads and markers were not imported"),
    ("Запасний варіант зображення (switch)", "Fallback version of the image (switch)"),
    ("Скрипти у файлі не виконуються", "Scripts in the file are not run"),
    ("Анімацію не враховано", "Animation was ignored"),
    ("Текст (text): щоб перенести, перетворіть його на криві", "Text: convert it to curves to import it"),
    ("Зображення (image)", "Image"),
    ("Вбудований вміст ({})", "Embedded content ({})"),
    ("Невідомий елемент ({})", "Unknown element ({})"),
    ("Вкладене зображення без правильного розміру (viewBox)", "A nested image without a valid size (viewBox)"),
    ("Копія (use) без посилання на оригінал", "A copy (use) without a link to the original"),
    ("Копія (use) з іншого файла: зовнішні файли не відкриваємо", "A copy (use) from another file: external files are not opened"),
    ("Копія (use) фігури, якої немає у файлі", "A copy (use) of a shape that is not in the file"),
    ("Копія (use), що містить сама себе", "A copy (use) that contains itself"),
    ("Копія (use): зіпсовані розміри", "A copy (use): damaged sizes"),
    ("Прихований об'єкт (visibility)", "Hidden object (visibility)"),
    ("Зіпсовані координати ({})", "Damaged coordinates ({})"),
    ("Пунктир (stroke-dasharray) став суцільною лінією", "A dashed line (stroke-dasharray) became solid"),
    ("Зіпсовані розміри", "Damaged sizes"),
    ("Список точок зіпсовано: взято частину до помилки", "The list of points is damaged: the part before the error was taken"),
    ("Контур зіпсовано: взято частину до помилки", "The contour is damaged: the part before the error was taken"),
    ("Контур завеликий: взято лише його початок", "The contour is too large: only its beginning was taken"),
    ("Білий колір шару записано чорним: на білому аркуші білих ліній не видно", "The white layer color was written as black: white lines are not visible on a white sheet"),
    ("{} (шар «{}», {} шт.)", "{} (layer “{}”, {} pcs)"),
    ("Фігура менша за 0,000001 мм", "The shape is smaller than 0.000001 mm"),
    ("Криву такого виду SVG не має: записано ламаною з точністю 0,001 мм", "SVG has no curve of this kind: it was written as a polyline with a tolerance of 0.001 mm"),
    // units
    ("міліметри", "millimeters"),
    ("сантиметри", "centimeters"),
    ("метри", "meters"),
    ("дюйми", "inches"),
    ("фути", "feet"),
    ("міли (0,001 дюйма)", "mils (0.001 inch)"),
    ("мікрони", "microns"),
    ("пікселі (1/96 дюйма)", "pixels (1/96 inch)"),
];

/// Рядки, які є даними, а не текстом: їх не перекладаємо.
pub const DATA: &[&str] = &[];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Format, Import, Level, Report, Units, read_pdf, read_plt, read_svg};
    use rizak_core::{Document, Lang, Layer, Object, Shape, pt};

    #[test]
    fn every_text_is_translated() {
        assert_eq!(rizak_core::table_faults(EN), Vec::<String>::new());
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        // native.rs перекладається окремо
        assert_eq!(rizak_core::untranslated(&src, EN, DATA, &[]), Vec::<String>::new());
    }

    #[test]
    fn messages_follow_the_language() {
        rizak_core::add_translations(EN);
        let layer = |name: &str, visible| Layer { name: name.into(), color: [0; 3], visible };
        let objects = vec![Object::new(0, Shape::Circle { c: pt(0.0, 0.0), r: 50_000.0 }), Object::new(1, Shape::Circle { c: pt(0.0, 0.0), r: 1e-9 })];
        let doc = Document { layers: vec![layer("A", true), layer("B", false)], objects };
        let import = Import { doc: doc.clone(), report: Report::default(), units: Some(Units::Inch) };
        let texts = || {
            let svg = read_svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="9mm" height="9mm"><circle r="-1"/><text>a</text></svg>"#.to_vec()).unwrap();
            let skipped: Vec<String> = svg.report.of(Level::Skipped).map(|i| i.text.clone()).collect();
            let plt = Format::Plt.write(&doc).unwrap().notes;
            let locked = read_pdf(b"%PDF-1.4 trailer << /Encrypt 1 0 R >>".to_vec()).unwrap_err();
            (import.doubt().unwrap(), skipped, plt, Format::Svg.write(&doc).unwrap().notes, read_plt(vec![]).unwrap_err(), locked)
        };
        let uk = texts();
        rizak_core::set_lang(Lang::En);
        let en = texts();
        rizak_core::set_lang(Lang::Uk);

        assert_eq!(uk.0, "У файлі вказано «дюйми», але тоді креслення має незвичний розмір: 2540,0 м.");
        assert_eq!(en.0, "The file says “inches”, but that gives the drawing an unusual size: 2540.0 m.");
        assert_eq!(uk.1, ["Порожня фігура (circle)", "Текст (text): щоб перенести, перетворіть його на криві"]);
        assert_eq!(en.1, ["Empty shape (circle)", "Text: convert it to curves to import it"]);
        assert_eq!(uk.2[1], "Дуги й криві записано короткими відрізками з точністю 0,01 мм: 1");
        // число лишається наприкінці після «: »: вікно програми його відрізає
        assert_eq!(en.2, ["Hidden layers were not written, so that the plotter does not cut them: 1", "Arcs and curves were written as short segments with a tolerance of 0.01 mm: 1"]);
        assert_eq!(uk.3, ["Фігура менша за 0,000001 мм — шар «B»: 1"]);
        assert_eq!(en.3, ["The shape is smaller than 0.000001 mm — layer “B”: 1"]);
        assert_eq!(en.4, "This does not look like a PLT (HPGL) file: it has no commands.");
        // відмова через шифрування впізнається і не підміняється іншою: порівнюється вже перекладений текст
        assert_eq!(en.5, "The file is encrypted, and Rizak does not read such files. Save a copy without a password or restrictions and open that.");
    }
}
