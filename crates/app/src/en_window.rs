//! Англійські тексти: (український текст із коду, переклад).
pub const EN: &[(&str, &str)] = &[
    ("Закрити вікно", "Close window"),
    ("Зменшити вікно", "Restore window"),
    ("Розгорнути вікно", "Maximize window"),
    ("Згорнути вікно", "Minimize window"),
    ("На весь екран", "Full screen"),
    ("Вийти", "Quit"),
    // app.rs
    ("Не вдалося відкрити «{}»: {}", "Could not open “{}”: {}"),
    ("Файл більший за 1 ГБ.", "The file is larger than 1 GB."),
    ("Читаю «{}»…", "Reading “{}”…"),
    ("Спершу закрийте вікно вибору файла.", "Close the file selection window first."),
    ("Зберегти креслення", "Save drawing"),
    ("Вибір файла…", "Choosing a file…"),
    ("Готую «{}»…", "Preparing “{}”…"),
    ("Зберігаю «{}»…", "Saving “{}”…"),
    ("Відкрити креслення", "Open drawing"),
    ("Усі креслення ({})", "All drawings ({})"),
    ("Готую виправлення…", "Preparing the fix…"),
    (
        "У файл «{}» Rizak не записує. Змініть розширення на .dxf, .svg або .plt.",
        "Rizak cannot write to “{}”. Change the extension to .dxf, .svg or .plt.",
    ),
    ("Не вдалося зберегти «{}»: {}", "Could not save “{}”: {}"),
    ("Сталася внутрішня помилка. Креслення не змінилося.", "An internal error occurred. The drawing has not changed."),
    ("Файла «{}» вже немає.", "File “{}” no longer exists."),
    ("Перевіряю…", "Checking…"),
    ("Шукаю деталі…", "Looking for parts…"),
    ("Відкрити файл…", "Open file…"),
    ("Нове креслення", "New drawing"),
    ("або перетягніть файл сюди", "or drag a file here"),
    ("Відеокарта не змогла показати креслення: {}", "The graphics card could not display the drawing: {}"),
    // panels.rs
    ("менше 0,001", "less than 0.001"),
    ("Нове креслення (Ctrl+N)", "New drawing (Ctrl+N)"),
    ("Відкрити", "Open"),
    ("Відкрити DXF, SVG, PLT або PDF (Ctrl+O)", "Open DXF, SVG, PLT or PDF (Ctrl+O)"),
    ("Зберегти", "Save"),
    ("Зберегти (Ctrl+S)", "Save (Ctrl+S)"),
    ("Зберегти як… (Ctrl+Shift+S)", "Save as… (Ctrl+Shift+S)"),
    ("Скасувати (Ctrl+Z)", "Undo (Ctrl+Z)"),
    ("Повернути (Ctrl+Shift+Z або Ctrl+Y)", "Redo (Ctrl+Shift+Z or Ctrl+Y)"),
    ("Показати все (F)", "Show all (F)"),
    ("Перегляд шляху (F5)", "Beam path preview (F5)"),
    ("Світла тема", "Light theme"),
    ("Темна тема", "Dark theme"),
    ("Довідка (F1)", "Help (F1)"),
    ("Кут", "Corner"),
    (" мм", " mm"),
    ("Скруглити", "Round"),
    ("Дуга такого радіуса", "An arc of this radius"),
    ("Фаска", "Chamfer"),
    ("Стільки мм уздовж кожної сторони", "This many mm along each side"),
    ("Ще", "More"),
    ("Прибрати вузол (Delete)", "Remove node (Delete)"),
    ("Сусіди з'єднаються прямою", "Its neighbors are joined by a straight line"),
    ("Розірвати контур (B)", "Break contour (B)"),
    ("Замкнений контур стане лінією, а лінія — двома", "A closed contour becomes a line, a line becomes two"),
    ("Почати різ звідси", "Start the cut here"),
    ("Лише для замкненого контуру", "Only for a closed contour"),
    ("Замкнути контур", "Close contour"),
    ("З'єднати кінці прямою", "Join the ends with a straight line"),
    ("Радіус", "Radius"),
    ("Кутів", "Corners"),
    ("Променів", "Points"),
    ("Внутрішній радіус", "Inner radius"),
    ("Вирізати", "Cut"),
    ("Копіювати", "Copy"),
    ("Вставити", "Paste"),
    ("Дублювати", "Duplicate"),
    ("Видалити", "Delete"),
    ("Згрупувати", "Group"),
    ("Розгрупувати", "Ungroup"),
    ("Розгрупувати все", "Ungroup all"),
    ("Файл не відкрито", "No file open"),
    ("Креслення {}", "Drawing {}"),
    ("Поставити на поле", "Move to work area"),
    ("{} поза полем", "{} outside the work area"),
    ("Креслення більше за поле", "The drawing is larger than the work area"),
    ("Крок сітки й стрілок", "Step of the grid and arrow keys"),
    ("Сітка", "Grid"),
    ("Прив'язки", "Snaps"),
    ("Кінці, середини, центри й сітка (F3)", "Ends, midpoints, centers and grid (F3)"),
    ("Допуск", "Tolerance"),
    ("Менші розриви — помилка, більші — задум.", "Smaller gaps are errors, larger ones are intended."),
    ("Перевірити", "Check"),
    ("Проблем не знайдено", "No problems found"),
    ("Виправити: {}", "Fix: {}"),
    ("Проблеми схованих шарів не показано.", "Problems on hidden layers are not shown."),
    ("Позначити всі", "Select all"),
    ("Розрив {} мм", "Gap {} mm"),
    ("Збіг на {} мм", "Overlap {} mm"),
    ("Розбити на деталі", "Split into parts"),
    ("Шари з рамкою аркуша й розмірами спершу сховайте.", "First hide the layers with the sheet frame and dimensions."),
    ("Замкнених деталей немає", "No closed parts"),
    ("Створено груп: {}", "Groups created: {}"),
    (
        "Нових груп немає: деталі вже згруповано або з одного контуру.",
        "No new groups: the parts are already grouped or have a single contour.",
    ),
    ("Згрупувати деталі", "Group parts"),
    ("Деталь з отворами й гравіюванням — одна група", "A part with its holes and engraving is one group"),
    ("Поза деталями", "Outside parts"),
    ("отвір", "hole"),
    ("отвори", "holes"),
    ("отворів", "holes"),
    ("Відкрито з", "Opened from"),
    ("Збережено в", "Saved to"),
    ("Нове креслення, розміри в мм", "New drawing, sizes in mm"),
    ("Одиниці у файлі", "Units in the file"),
    ("Змінити…", "Change…"),
    ("Якщо розмір неправильний", "If the size is wrong"),
    ("Перенесено {} з {} об'єктів", "Imported {} of {} objects"),
    ("Без втрат і змін", "No losses or changes"),
    ("Не перенесено", "Not imported"),
    ("Змінено", "Changed"),
    ("До відома", "For your information"),
    (" — шар «{}»", " — layer “{}”"),
    // props.rs
    ("ліворуч унизу", "bottom left"),
    ("унизу", "bottom"),
    ("праворуч унизу", "bottom right"),
    ("ліворуч", "left"),
    ("посередині", "center"),
    ("праворуч", "right"),
    ("ліворуч угорі", "top left"),
    ("угорі", "top"),
    ("праворуч угорі", "top right"),
    ("Група: {}", "Group: {}"),
    ("Вибрано {}, груп: {}", "Selected {}, groups: {}"),
    ("Вибрано {}", "Selected {}"),
    ("разом {} мм", "total {} mm"),
    ("довжина {} мм", "length {} mm"),
    ("Опорна точка: відлік X і Y, лишається на місці", "Reference point: X and Y are measured from it, it stays in place"),
    ("Ш", "W"),
    ("В", "H"),
    ("Зберігати пропорції", "Keep proportions"),
    ("Інакше кола стануть еліпсами, а контури з дугами розпадуться", "Otherwise circles become ellipses and contours with arcs fall apart"),
    ("Діаметр", "Diameter"),
    ("Довжина", "Length"),
    ("Кут, °", "Angle, °"),
    ("Повернути на 90° ліворуч", "Rotate 90° left"),
    ("Повернути на 90° праворуч", "Rotate 90° right"),
    ("Дзеркало по горизонталі", "Mirror horizontally"),
    ("Дзеркало по вертикалі", "Mirror vertically"),
    ("Поворот, °", "Rotation, °"),
    ("Вирівняти ліві краї", "Align left edges"),
    ("Вирівняти центри по вертикальній лінії", "Align centers on a vertical line"),
    ("Вирівняти праві краї", "Align right edges"),
    ("Вирівняти верхні краї", "Align top edges"),
    ("Вирівняти центри по горизонтальній лінії", "Align centers on a horizontal line"),
    ("Вирівняти нижні краї", "Align bottom edges"),
    ("Однакові проміжки по горизонталі", "Equal horizontal gaps"),
    ("Однакові проміжки по вертикалі", "Equal vertical gaps"),
    ("Згрупувати (Ctrl+G)", "Group (Ctrl+G)"),
    ("Розгрупувати (Ctrl+U)", "Ungroup (Ctrl+U)"),
    ("Допуск {} мм — у вкладці «Перевірка»", "Tolerance {} mm, set in the “Check” tab"),
    ("З'єднати в контур", "Join into contour"),
    (
        "Кінці ліній не сходяться ближче ніж на {} мм або лінії на різних шарах.",
        "The line ends are not within {} mm of each other, or the lines are on different layers.",
    ),
    ("Розбити на відрізки", "Split into lines"),
    ("Шар", "Layer"),
    ("різні", "various"),
    // layers.rs
    ("Показати всі", "Show all"),
    ("Сховати всі", "Hide all"),
    ("Додати", "Add"),
    ("Новий шар", "New layer"),
    ("Активний шар", "Active layer"),
    ("Назва шару", "Layer name"),
    ("Колір шару", "Layer color"),
    ("Вибрати все", "Select all"),
    ("Видалити можна лише порожній шар", "Only an empty layer can be deleted"),
    ("Показати або сховати", "Show or hide"),
    ("без виводу", "no output"),
    // materials.rs
    ("Потужність, %", "Power, %"),
    ("Швидкість, мм/с", "Speed, mm/s"),
    ("Проходи", "Passes"),
    ("Мін. потужність, %", "Min. power, %"),
    ("Обдув", "Air assist"),
    ("Так", "Yes"),
    ("Ні", "No"),
    ("Більше 0, до {}", "Above 0, up to {}"),
    ("Ціле, 1–{}", "Whole number, 1–{}"),
    ("Спершу потужність", "Power first"),
    ("Не більше за потужність", "Not above the power"),
    ("Впишіть потужність і швидкість", "Enter the power and speed"),
    ("Впишіть потужність", "Enter the power"),
    ("Впишіть швидкість", "Enter the speed"),
    ("Мін. потужність більша за найбільшу", "The min. power is above the maximum"),
    ("{} мм/с", "{} mm/s"),
    ("На поворотах. Порожньо — як потужність", "At corners. Empty: same as the power"),
    ("Впишіть назву", "Enter a name"),
    ("Така назва вже є", "This name already exists"),
    ("Матеріал: {}", "Material: {}"),
    ("Вибрати матеріал…", "Choose material…"),
    ("Режими лазера — з матеріалу", "Laser settings come from the material"),
    ("Без матеріалу", "No material"),
    ("Додати…", "Add…"),
    ("Змінити матеріал", "Edit material"),
    ("Новий матеріал", "New material"),
    ("Назва", "Name"),
    ("Назва матеріалу", "Material name"),
    ("Скасувати", "Cancel"),
    ("Точно видалити?", "Really delete?"),
    // jobs.rs
    ("Різати", "Cut"),
    ("Недоріз", "Score"),
    ("Гравіювати", "Engrave"),
    ("Рамка аркуша", "Sheet frame"),
    ("Не вказано", "Not set"),
    ("Виводити", "Output"),
    ("Робота", "Operation"),
    ("Для всіх шарів цього кольору", "For all layers of this color"),
    ("Черга", "Order"),
    ("1 — першим, порожньо — останнім", "1 is first, empty is last"),
    ("Спершу виберіть роботу", "Choose the operation first"),
    ("Чи потрапить цей колір у файл станка", "Whether this color goes into the machine file"),
    ("ще {}", "{} more"),
    // machine.rs
    ("Вибрати станок…", "Choose machine…"),
    ("Станок: {}", "Machine: {}"),
    ("Розмір поля — зі станка", "The work area size comes from the machine"),
    ("Прибрати «{}» зі списку", "Remove “{}” from the list"),
    ("Додати свій станок…", "Add your machine…"),
    ("Свій станок", "Your machine"),
    ("Назва станка", "Machine name"),
    ("Ширина, мм", "Width, mm"),
    ("Висота, мм", "Height, mm"),
    ("Розмір робочого поля, а не корпусу.", "The size of the work area, not of the case."),
    ("Ширина й висота — від 1 до 100 000 мм.", "Width and height must be from 1 to 100 000 mm."),
    ("Додати станок", "Add machine"),
    // desk.rs
    ("Не вдалося запам'ятати налаштування: {}", "Could not save the settings: {}"),
    ("Поле", "Area"),
    ("Робоче поле, у файл не записується", "Work area, not saved to the file"),
    ("Ширина поля", "Work area width"),
    ("Висота поля", "Work area height"),
    ("мм", "mm"),
    ("Розміри", "Sizes"),
    // tabs.rs
    ("Шари", "Layers"),
    ("Перевірка", "Check"),
    ("Файл", "File"),
    ("Деталі", "Parts"),
    ("Розкладка", "Nesting"),
    ("Відступ і різ", "Offset & cut"),
    // dialogs.rs
    ("Не вийшло", "Something went wrong"),
    ("Гаразд", "OK"),
    ("У яких одиницях це креслення?", "What units is this drawing in?"),
    ("Виберіть справжній розмір:", "Choose the real size:"),
    ("Що зміниться", "What will change"),
    ("Виправити не вдалося, креслення без змін.", "Nothing could be fixed, the drawing is unchanged."),
    ("Закрити", "Close"),
    ("Прибрано зайвого", "Extras removed"),
    ("З'єднано розривів", "Gaps joined"),
    ("Найбільше зміщення", "Largest shift"),
    ("{} мм", "{} mm"),
    ("Скасувати можна через Ctrl+Z.", "You can undo this with Ctrl+Z."),
    ("Застосувати", "Apply"),
    ("Зберегти зміни?", "Save changes?"),
    ("Файл відрізнятиметься від креслення", "The file will differ from the drawing"),
    ("Замінити наявний файл?", "Replace the existing file?"),
    ("Без збереження зміни зникнуть.", "Unsaved changes will be lost."),
    ("«{}» уже існує. Повернути старий вміст не вийде.", "“{}” already exists. Its old content cannot be recovered."),
    ("Замінити", "Replace"),
    ("Не зберігати", "Don't save"),
    // pages.rs
    ("Яку сторінку відкрити?", "Which page to open?"),
    ("Сторінка", "Page"),
    ("із {}", "of {}"),
    // opened.rs
    ("Різ", "Cut"),
    ("Гравіювання", "Engraving"),
    ("Креслення.{}", "Drawing.{}"),
    (
        "Не буде того, що не перенесено під час відкриття: {}. Перелік — у вкладці «Файл».",
        "What was not imported on opening will be missing: {}. See the list in the “File” tab.",
    ),
    ("Дуже сплющені еліпси стануть ламаними: {}.", "Very flat ellipses will become polylines: {}."),
    (
        "Групи у файл поки не записуються: після відкриття об'єкти будуть окремими. Груп: {}.",
        "Groups are not saved to the file yet: after opening, the objects will be separate. Groups: {}.",
    ),
    ("Шар {}", "Layer {}"),
    // recent.rs
    ("Останні файли", "Recent files"),
    // commands.rs
    ("Неправильний розмір", "Invalid size"),
    // canvas.rs
    ("так не вийде", "not possible"),
    ("{} мм   ΔX {}   ΔY {}", "{} mm   ΔX {}   ΔY {}"),
    ("Аркуш {}{}", "Sheet {}{}"),
    // autosave.rs
    ("не вдалося зайняти теку", "could not reserve a folder"),
    ("Не вдалося видалити копію «{}»: {}", "Could not delete the copy “{}”: {}"),
    ("Початок копії зіпсовано.", "The beginning of the copy is damaged."),
    ("Креслення завелике.", "The drawing is too large."),
    ("внутрішня помилка", "internal error"),
    ("Копія для відновлення після збою не працює: {}", "The crash recovery copy is not working: {}"),
    ("щойно", "just now"),
    ("{} хв тому", "{} min ago"),
    ("{} год тому", "{} h ago"),
    ("{} тому", "{} ago"),
    ("день", "day"),
    ("дні", "days"),
    ("днів", "days"),
    ("Копію не вдалося прочитати", "The copy could not be read"),
    ("Відновити незбережене?", "Restore unsaved work?"),
    ("Копія: {}", "Copy: {}"),
    ("Відновити", "Restore"),
    ("Видалити копію", "Delete copy"),
    ("Пізніше", "Later"),
    // startup.rs
    (
        "Не вдалося відкрити вікно: немає з'єднання з графічним сеансом системи.",
        "Could not open the window: there is no connection to the system's graphical session.",
    ),
    (
        "Не вдалося відкрити вікно: для нього потрібен OpenGL 2.1 або новіший.\n\
         Оновіть драйвер відеокарти. У віртуальній машині ввімкніть 3D-прискорення, а замість віддаленого стола запустіть програму на самому комп'ютері.",
        "Could not open the window: it needs OpenGL 2.1 or newer.\n\
         Update the graphics driver. In a virtual machine, turn on 3D acceleration; instead of a remote desktop, run the program on the computer itself.",
    ),
    ("Програма несподівано зупинилася. Незбережені зміни могли втратитися.", "The program stopped unexpectedly. Unsaved changes may be lost."),
    ("\nЖурнал: {}", "\nLog: {}"),
    ("{}\n\nТехнічна помилка: {}{}", "{}\n\nTechnical error: {}{}"),
    ("невідомий збій", "unknown failure"),
    // settings.rs
    ("Зміни налаштувань у цьому вікні не запам'ятаються.", "Settings changed in this window will not be saved."),
    ("Не вдалося прочитати налаштування «{}»: {}", "Could not read the settings “{}”: {}"),
    (
        "У файлі налаштувань є зіпсовані знаки, тож прочиталося не все. Копія файла — «{}».",
        "The settings file has damaged characters, so not everything was read. A copy of the file is “{}”.",
    ),
    // help.rs
    ("Відкрийте файл або намалюйте інструментами ліворуч.", "Open a file or draw with the tools on the left."),
    ("«Перевірка» — знайдіть і виправте розриви та повтори.", "“Check”: find and fix gaps and duplicates."),
    (
        "«Вибрати станок…» — поле візьме його розмір. Креслення поза полем — «Поставити на поле».",
        "“Choose machine…”: the work area takes its size. If the drawing is outside the work area, press “Move to work area”.",
    ),
    ("«Шари» — робота для кожного кольору й матеріал.", "“Layers”: the operation for each color and the material."),
    ("F5 — що й у якому порядку різатиметься.", "F5: what will be cut and in what order."),
    ("«Зберегти» — креслення.", "“Save”: the drawing."),
    ("«.rd (проба)» у перегляді — файл для контролера Ruida.", "“.rd (trial)” in the preview: a file for the Ruida controller."),
    (
        "Файл .rd на станку ще не перевірено. Перший запуск — з вимкненим лазером.",
        "The .rd file has not been tested on a machine yet. Do the first run with the laser off.",
    ),
    ("Клавіші", "Keys"),
    ("Перші кроки", "First steps"),
    ("Про програму", "About"),
    ("Зберегти як…", "Save as…"),
    ("Повернути", "Redo"),
    ("Показати все", "Show all"),
    ("Перегляд шляху", "Beam path preview"),
    ("Перервати або зняти вибір", "Cancel or clear the selection"),
    ("Змінити одиниці", "Change units"),
    ("Виправити", "Fix"),
    ("Довідка", "Help"),
    ("Зсув на крок сітки, Shift — на 10", "Move by one grid step, with Shift by 10"),
    ("Прибрати вузол", "Remove node"),
    ("Розірвати контур у вузлі", "Break contour at node"),
    ("Різати першим", "Cut first"),
    ("Різати раніше", "Cut earlier"),
    ("Різати пізніше", "Cut later"),
    ("Різати останнім", "Cut last"),
    ("Стрілки", "Arrows"),
    (" або ", " or "),
    ("Інструменти", "Tools"),
    ("Команди", "Commands"),
    ("Вибір", "Selection"),
    ("Shift+клік", "Shift+click"),
    ("Додати до вибраного або зняти", "Add to or remove from the selection"),
    ("{}+клік", "{}+click"),
    ("Один об'єкт із групи", "One object of a group"),
    ("Малювання", "Drawing"),
    ("Прийняти розмір, закінчити ламану", "Accept the size, finish the polyline"),
    ("Замкнути ламану", "Close the polyline"),
    ("Стерти цифру або вершину ламаної", "Erase a digit or a polyline vertex"),
    ("Крок 15°, квадрат, коло", "15° step, square, circle"),
    ("Пробіл", "Space"),
    ("Тримати й тягнути — рухати полотно", "Hold and drag to move the canvas"),
    ("Вікно «Текст»", "“Text” window"),
    ("Додати текст", "Add text"),
    ("Сусідня лінія, Shift — через 10", "Next or previous line, with Shift by 10"),
    ("На початок", "To the start"),
    ("У кінець", "To the end"),
    ("Версія {}", "Version {}"),
    ("Відкритий редактор креслень для лазера, ЧПК і плотера.", "An open drawing editor for lasers, CNC machines and plotters."),
    ("Ліцензія GPL-3.0-or-later: вільна програма, без гарантій.", "License GPL-3.0-or-later: free software, no warranty."),
    ("Ліцензії бібліотек", "Library licenses"),
    (
        "Не пов'язано з виробниками станків, контролерів і інших програм.",
        "Not affiliated with the makers of machines, controllers or other programs.",
    ),
];
/// Рядки, які є даними, а не текстом: їх не перекладаємо.
#[cfg(test)]
pub const DATA: &[&str] = &[
    // назви кольорів із color_name: за ними jobs.rs вибирає роботу
    "чорний",
    "сірий",
    "зелений",
    "помаранчевий",
    // журнал rizak.log читає розробник
    "збій ({:?}, згладжування {}): {}",
    "повторний запуск, згладжування {}",
    "повторний запуск не вдався: {e}",
    "паніка: {}{place}",
    "без опису",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Window;
    use rizak_core::{Lang, set_lang, tf, tr};

    /// Файли з таблицею en_work.rs і тестові.
    const SKIP: [&str; 18] = [
        "cutting", "nesting", "preview", "export", "tools", "mod.rs", "node.rs", "draft.rs", "grip.rs", "textbox", "text.rs", "contour", "leads", "arrays", "en_", "script", "testing", "_tests",
    ];

    #[test]
    fn every_text_is_translated() {
        assert_eq!(rizak_core::table_faults(EN), Vec::<String>::new());
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = rizak_core::untranslated(&src, EN, DATA, &SKIP);
        // модуль тестів в opened.rs відкритий для інших тестів, а «pub mod» пошук від коду не відрізає
        let opened = include_str!("opened.rs").split("pub mod tests").next().unwrap_or_default();
        missing.retain(|m| m.strip_prefix("opened.rs: ").is_none_or(|text| opened.contains(text)));
        assert_eq!(missing, Vec::<String>::new());
    }

    #[test]
    fn window_speaks_english() {
        rizak_core::add_translations(EN);
        let mut w = Window::new();
        w.press("EN");
        assert!(w.find("Save (Ctrl+S)").is_some() && w.find("Зберегти (Ctrl+S)").is_none());
        w.press("Layers");
        w.press("Hide all");
        for tab in ["Check", "File", "Parts", "Nesting", "Offset & cut", "Layers"] {
            w.press(tab);
            assert!(w.side_right() <= 1280.0, "{tab}");
        }
        assert_eq!(w.app.opened.as_ref().unwrap().title(), "New drawing — Rizak");
        let ctx = w.ctx.clone();
        w.app.open_recent(&ctx, "/no/such/folder/part.dxf".into());
        assert_eq!(w.app.error.take().as_deref(), Some("File “part.dxf” no longer exists."));
        w.press("UK");
        assert!(w.find("Зберегти (Ctrl+S)").is_some() && rizak_core::lang() == Lang::Uk);
    }

    #[test]
    fn words_of_files_stay_ukrainian() {
        rizak_core::add_translations(EN);
        let jobs = || {
            let j = crate::jobs::Jobs::default();
            ([[0, 0, 0], [0, 255, 0], [255, 128, 0]].map(|c| j.of(c)), crate::jobs::Jobs::parse("job=ff0000 engrave\n").text())
        };
        let uk = jobs();
        set_lang(Lang::En);
        let (en, name, limit) = (jobs(), crate::jobs::Job::Score.name(), tf!("Більше 0, до {}", 100));
        set_lang(Lang::Uk);
        assert!(uk == en, "{:?}", en.1);
        assert_eq!((name, limit.as_str(), tr("Недоріз")), ("Score", "Above 0, up to 100", "Недоріз"));
    }
}
