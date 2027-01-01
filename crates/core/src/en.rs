//! Англійські тексти ядра: (український текст із коду, переклад).
pub const EN: &[(&str, &str)] = &[
    // назви кольорів
    ("чорний", "black"),
    ("білий", "white"),
    ("сірий", "gray"),
    ("червоний", "red"),
    ("коричневий", "brown"),
    ("помаранчевий", "orange"),
    ("жовтий", "yellow"),
    ("зелений", "green"),
    ("блакитний", "light blue"),
    ("синій", "blue"),
    ("фіолетовий", "purple"),
    ("рожевий", "pink"),
    // правки
    ("Неправильне або завелике число", "The number is invalid or too large"),
    ("Результат виходить за межі креслення", "The result goes beyond the drawing limits"),
    ("Пряма дзеркала задана однією точкою", "The mirror line is set by a single point"),
    ("Масштаб не може бути нульовим", "The scale cannot be zero"),
    ("Неправильний розмір", "Invalid size"),
    ("Розмір не може бути нульовим", "The size cannot be zero"),
    ("Фігура плоска: цей розмір змінити не можна", "The shape is flat: this size cannot be changed"),
    ("Забагато копій", "Too many copies"),
    ("Копії виходять за межі креслення", "The copies go beyond the drawing limits"),
    ("Потрібен хоча б один стовпець і рядок", "At least one column and one row are needed"),
    ("Потрібна хоча б одна копія", "At least one copy is needed"),
    ("Немає такого шару", "No such layer"),
    ("Допуск з'єднання має бути від 0 до 10 мм", "The joining tolerance must be from 0 to 10 mm"),
    // групи
    ("Щоб згрупувати, виберіть щонайменше два об'єкти", "Select at least two objects to group"),
    ("Вибране вже є однією групою", "The selection is already one group"),
    ("Забагато груп одна в одній", "Too many nested groups"),
    ("У вибраному немає груп", "There are no groups in the selection"),
    // заливка
    ("Крок заливки має бути не меншим за 0,01 мм", "The fill step must be at least 0.01 mm"),
    ("Кут заливки: потрібне число", "Fill angle: a number is needed"),
    ("Немає шару з номером {}", "There is no layer number {}"),
    ("Серед вибраного є фігура з неправильними координатами", "The selection has a shape with invalid coordinates"),
    ("Заливка має понад {} ліній: збільште крок або виберіть менше", "The fill has more than {} lines: increase the step or select less"),
    // обрізання й розріз
    ("Немає такого об'єкта", "No such object"),
    (
        "Обрізати можна відрізки, дуги, кола й контури; криву чи еліпс спершу розбийте на вузли",
        "Only lines, arcs, circles and contours can be trimmed; convert a curve or an ellipse to nodes first",
    ),
    ("Тут нема чого обрізати: об'єкт ні з чим не перетинається", "Nothing to trim here: the object does not cross anything"),
    ("Тут нема чого обрізати", "Nothing to trim here"),
    ("Проведіть лінію розрізу", "Draw the split line"),
    ("Лінія розрізу нічого не перетнула", "The split line did not cross anything"),
    ("Вибрані об'єкти не перетинаються", "The selected objects do not cross each other"),
    // завдання для верстата
    ("швидкість має бути більшою за 0", "the speed must be greater than 0"),
    ("потужність має бути більшою за 0 і до 100 %", "the power must be greater than 0 and up to 100 %"),
    ("мінімальна потужність має бути від 0 до максимальної", "the minimum power must be from 0 to the maximum power"),
    ("проходи — щонайменше один", "at least one pass is needed"),
    ("«{}»: {}", "“{}”: {}"),
    ("«{}»: у фігури неправильні координати", "“{}”: a shape has invalid coordinates"),
    ("Завдання завелике для верстата: розділіть креслення", "The job is too large for the machine: split the drawing"),
    ("Немає чого різати", "Nothing to cut"),
    ("Креслення виходить за межі поля", "The drawing goes beyond the work area"),
    // вхід, вихід, перемички
    ("вхід має бути від 0 до 100 мм", "the lead-in must be from 0 to 100 mm"),
    ("вихід має бути від 0 до 100 мм", "the lead-out must be from 0 to 100 mm"),
    ("перекриття має бути від 0 до 100 мм", "the overcut must be from 0 to 100 mm"),
    ("ширина перемички має бути від 0 до 100 мм", "the tab width must be from 0 to 100 mm"),
    ("перемичок має бути не більше 99", "there can be no more than 99 tabs"),
    ("ширина перемички має бути більшою за 0", "the tab width must be greater than 0"),
    // розкладка
    ("Неправильне значення: {}", "Invalid value: {}"),
    ("поле від краю", "edge margin"),
    ("проміжок", "gap"),
    ("ширина аркуша", "sheet width"),
    ("висота аркуша", "sheet height"),
    ("Розмір аркуша має бути більший за нуль", "The sheet size must be greater than zero"),
    ("Поля більші за аркуш", "The margins are larger than the sheet"),
    ("Неправильний ліміт часу", "Invalid time limit"),
    ("Крок повороту — від 0,1° до 360°", "The rotation step must be from 0.1° to 360°"),
    ("Забагато копій: можна до {}", "Too many copies: up to {} allowed"),
    ("Список деталей не від цього креслення", "The list of parts belongs to another drawing"),
    ("Розкладку скасовано", "Nesting canceled"),
    // вузли
    ("Розмір кута має бути більший за нуль", "The corner size must be greater than zero"),
    ("У вибраному немає кутів між прямими лініями", "The selection has no corners between straight lines"),
    ("Сторони закороткі для такого розміру: жодного кута не змінено", "The sides are too short for this size: no corners were changed"),
    ("Серед вибраного немає незамкнених контурів", "There are no open contours in the selection"),
    ("Нічого не вибрано", "Nothing is selected"),
    // відступ і ширина різу
    ("{}: потрібне число", "{}: a number is needed"),
    ("{}: не може бути меншою за 0,001 мм", "{}: cannot be less than 0.001 mm"),
    ("{}: завелика", "{}: too large"),
    ("Відстань", "Distance"),
    ("Крок між проходами", "Step between passes"),
    ("Відстань останнього проходу", "Distance of the last pass"),
    ("Половина ширини різу", "Half of the kerf"),
    ("Допуск наближення кривих має бути від 0,0001 до 10 мм", "The curve tolerance must be from 0.0001 to 10 mm"),
    ("Кількість проходів — від 1 до {}", "The number of passes must be from 1 to {}"),
    ("Ширина різу має бути більшою за нуль", "The kerf must be greater than zero"),
    (
        "Не вдалося скласти контури: їхні межі майже збігаються. Зсуньте один із них або виправте креслення",
        "Could not combine the contours: their edges almost coincide. Move one of them or fix the drawing",
    ),
    // черга різання
    (
        "Забагато об'єктів, щоб шукати найкоротший шлях: {}. Виберіть частину креслення — не більше ніж {}.",
        "Too many objects to search for the shortest path: {}. Select a part of the drawing, no more than {}.",
    ),
];
/// Рядки, які є даними, а не текстом: їх не перекладаємо.
pub const DATA: &[&str] = &[];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Lang, Leads, Object, OffsetOptions, Shape, color_name, offset, pt, set_lang, tr};

    #[test]
    fn every_text_is_translated() {
        assert_eq!(crate::table_faults(EN), Vec::<String>::new());
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        // назви мов у lang.rs показують кожну нею самою
        assert_eq!(crate::untranslated(&src, EN, DATA, &["lang.rs"]), Vec::<String>::new());
    }

    #[test]
    fn messages_follow_the_language() {
        crate::add_translations(EN);
        let mut doc = Document::default();
        doc.objects.push(Object::new(0, Shape::Circle { c: pt(0.0, 0.0), r: 5.0 }));
        let messages = || {
            let wrong = |o: OffsetOptions, layer| offset(&doc, &[0], layer, &o).err().unwrap();
            let leads = Leads { tabs: 1, ..Leads::default() };
            (wrong(OffsetOptions { distance: f64::NAN, ..Default::default() }, 0), wrong(OffsetOptions::default(), 99), leads.check().unwrap_err())
        };
        let uk = messages();
        set_lang(Lang::En);
        let en = messages();
        let color = color_name([0, 0, 0]);
        let shown = tr(color);
        set_lang(Lang::Uk);
        assert_eq!((uk.0.as_str(), uk.1.as_str(), uk.2), ("Відстань: потрібне число", "Немає шару з номером 99", "ширина перемички має бути більшою за 0"));
        assert_eq!((en.0.as_str(), en.1.as_str(), en.2), ("Distance: a number is needed", "There is no layer number 99", "the tab width must be greater than 0"));
        // сама назва не залежить від мови: за нею вибирають роботу для кольору
        assert_eq!((color, shown), ("чорний", "black"));
    }
}
