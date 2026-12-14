//! Hints in Bulgarian (status-bar prompts and the "Ready" line). Command
//! and option names stay in English, as in Inventor, so that its help and
//! tutorials still match; only the sentences around them are translated.
//!
//! The choice is kept in `settings.json` (`~/.config/3dcadcraft`, or
//! `%APPDATA%\\3dcadcraft` on Windows).

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

static BULGARIAN: AtomicBool = AtomicBool::new(false);

/// Whether hints are shown in Bulgarian.
pub fn bulgarian() -> bool {
    BULGARIAN.load(Ordering::Relaxed)
}

/// Switches the hint language and remembers it.
pub fn set_bulgarian(on: bool) {
    BULGARIAN.store(on, Ordering::Relaxed);
    save();
}

fn settings_path() -> Option<std::path::PathBuf> {
    super::files::settings_path()
}

/// Loads the remembered choice (at start-up).
pub fn load() {
    let on = settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("hints_bulgarian")?.as_bool())
        .unwrap_or(false);
    BULGARIAN.store(on, Ordering::Relaxed);
}

fn save() {
    let Some(p) = settings_path() else { return };
    let mut v = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    v["hints_bulgarian"] = serde_json::Value::Bool(bulgarian());
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(&p, text);
    }
}

/// `s` in the hint language. Unknown sentences stay in English.
pub fn tr(s: &str) -> Cow<'_, str> {
    if !bulgarian() {
        return Cow::Borrowed(s);
    }
    match TABLE.iter().find(|(en, _)| *en == s) {
        Some((_, bg)) => Cow::Borrowed(bg),
        None => Cow::Borrowed(s),
    }
}

/// English → Bulgarian. Command names (before the colon) stay English.
const TABLE: &[(&str, &str)] = &[
    (
        "Pick the faces of the stack in the view",
        "Изберете лицата на веригата в изгледа",
    ),
    (
        "Add Dimension adds the chain's first member",
        "Добави размер добавя първото звено на веригата",
    ),
    ("Tolerance Calculator", "Калкулатор на допуски"),
    ("Tolerance Analysis", "Анализ на допуски"),
    (
        "Separated Hub Calculator",
        "Калкулатор на разглобяема главина",
    ),
    ("Slotted Hub Calculator", "Калкулатор на прорязана главина"),
    ("Drum Brake Calculator", "Калкулатор на барабанна спирачка"),
    ("Disc Brake Calculator", "Калкулатор на дискова спирачка"),
    ("Cone Brake Calculator", "Калкулатор на конусна спирачка"),
    ("Band Brake Calculator", "Калкулатор на лентова спирачка"),
    ("Bearing Calculator", "Калкулатор на лагер"),
    // The browser's Calculations folders of these calculators (record::kind_title).
    ("Calculations", "Изчисления"),
    ("Tolerance Chains", "Вериги от допуски"),
    ("Tolerance Analyses", "Анализи на допуски"),
    ("Separated Hubs", "Разглобяеми главини"),
    ("Slotted Hubs", "Прорязани главини"),
    ("Drum Brakes", "Барабанни спирачки"),
    ("Disc Brakes", "Дискови спирачки"),
    ("Cone Brakes", "Конусни спирачки"),
    ("Band Brakes", "Лентови спирачки"),
    ("Bearing Calculations", "Изчисления на лагери"),
    ("Engineer's Handbook", "Наръчник на инженера"),
    ("Type of Calculation", "Вид на изчислението"),
    ("Design Calculation", "Проектно изчисление"),
    ("Worst Case", "Най-неблагоприятен случай"),
    ("Statistical (RSS)", "Статистически (RSS)"),
    ("Tolerance Sharing", "Разпределяне на допуска"),
    ("Equal Tolerances", "Равни допуски"),
    ("Equal Precision", "Равна точност"),
    ("Closing Dimension", "Затварящ размер"),
    ("Closing Nominal", "Номинал на затварящия размер"),
    (
        "Closing Upper Deviation",
        "Горно отклонение на затварящия размер",
    ),
    (
        "Closing Lower Deviation",
        "Долно отклонение на затварящия размер",
    ),
    ("Dimensions", "Размери"),
    ("Chain Members", "Звена на веригата"),
    ("Stack", "Верига"),
    (
        "Tolerances from Part Dimensions",
        "Допуски от размерите на детайлите",
    ),
    (
        "Default Upper Deviation",
        "Горно отклонение по подразбиране",
    ),
    (
        "Default Lower Deviation",
        "Долно отклонение по подразбиране",
    ),
    ("Required Gap", "Изискана хлабина"),
    ("Members", "Звена"),
    ("Typed", "Въведено"),
    ("Add Dimension", "Добави размер"),
    ("Gap", "Хлабина"),
    ("Closing", "Затварящ"),
    (
        "Measured between the picked faces",
        "Измерено между избраните лица",
    ),
    (
        "Increasing (+) or decreasing (−): click to turn the member round",
        "Увеличаващо (+) или намаляващо (−): щракнете, за да обърнете звеното",
    ),
    (
        "The design finds the limits of the resultant member",
        "Проектирането намира границите на компенсиращото звено",
    ),
    (
        "Select the faces of the stack in order (each two make a member)",
        "Изберете лицата на веригата поред (всеки две образуват звено)",
    ),
    ("Worst Case Limits", "Граници при най-неблагоприятен случай"),
    (
        "Worst Case Tolerance",
        "Допуск при най-неблагоприятен случай",
    ),
    ("Statistical Limits", "Статистически граници"),
    ("Statistical Tolerance", "Статистически допуск"),
    ("Contributions", "Приноси"),
    ("Within the Required Limits", "В изискваните граници"),
    ("Hub Length Design", "Проектиране на дължината на главината"),
    ("Shaft Diameter Design", "Проектиране на диаметъра на вала"),
    ("Hub Length", "Дължина на главината"),
    ("Hub Outer Diameter", "Външен диаметър на главината"),
    ("Bolt Distance from Axis", "Разстояние на болта от оста"),
    ("Joint Properties", "Свойства на съединението"),
    ("Allowable Pressure (MPa)", "Допустимо налягане (MPa)"),
    ("Bolt Properties", "Свойства на болтовете"),
    ("Number of Joint Bolts", "Брой болтове"),
    ("Bolt Diameter", "Диаметър на болта"),
    (
        "Bolt Yield Strength (MPa)",
        "Граница на провлачане на болта (MPa)",
    ),
    (
        "Bolt Preload (% of Yield)",
        "Предварително натягане на болта (% от провлачането)",
    ),
    ("Bolt Force", "Сила в болта"),
    ("Clamping Force", "Сила на затягане"),
    ("Bore Pressure", "Налягане в отвора"),
    ("Slip Safety", "Сигурност срещу приплъзване"),
    ("Shortest Hub", "Най-къса главина"),
    ("Smallest Shaft", "Най-малък вал"),
    ("Calculate", "Изчисли"),
    ("Input Force", "Входна сила"),
    ("Brake Torque", "Спирачен момент"),
    ("Outside Diameter", "Външен диаметър"),
    ("Inside Diameter", "Вътрешен диаметър"),
    ("Friction Factor", "Коефициент на триене"),
    ("Brake Torque (N·m)", "Спирачен момент (N·m)"),
    ("Input Force (N)", "Входна сила (N)"),
    ("Number of Brakes", "Брой спирачки"),
    ("Schema", "Схема"),
    ("Two Shoes", "Две челюсти"),
    ("Lever Length", "Дължина на лоста"),
    ("Shoe Arm", "Рамо на челюстта"),
    ("Friction Arm", "Рамо на триенето"),
    ("Friction Surfaces", "Триещи повърхнини"),
    ("Cone Half Angle", "Половин ъгъл на конуса"),
    ("Band Arrangement", "Схема на лентата"),
    ("Slack End on Lever", "Слабият край на лоста"),
    ("Tight End on Lever", "Опънатият край на лоста"),
    ("Differential", "Диференциална"),
    ("Summing", "Сумираща"),
    ("Lever Length a", "Дължина на лоста a"),
    ("Arm b1", "Рамо b1"),
    ("Arm b2", "Рамо b2"),
    ("Length by Angle", "Дължина по ъгъл"),
    ("Wrap Angle", "Ъгъл на обхващане"),
    ("Allowable p·v (MPa·m/s)", "Допустимо p·v (MPa·m/s)"),
    ("Energy", "Енергия"),
    ("Energy Calculation", "Изчисление на енергията"),
    ("Brake Time from Torque", "Време за спиране от момента"),
    ("Brake Torque from Time", "Спирачен момент от времето"),
    ("Moment of Inertia (kg·m²)", "Инерционен момент (kg·m²)"),
    ("Start Speed (rpm)", "Начални обороти (rpm)"),
    ("End Speed (rpm)", "Крайни обороти (rpm)"),
    ("Brake Time (s)", "Време за спиране (s)"),
    ("Lining Pressure", "Налягане върху накладката"),
    ("Rim Speed", "Обиколна скорост"),
    ("Brake Time", "Време за спиране"),
    ("Torque Needed", "Необходим момент"),
    ("Specific Braking Power", "Специфична спирачна мощност"),
    ("Friction Radius", "Радиус на триене"),
    ("Normal Force", "Нормална сила"),
    ("Band Tensions", "Опъни в лентата"),
    (
        "Found by the calculation (see the results)",
        "Намира се от изчислението (вижте резултатите)",
    ),
    ("Required Capacity", "Необходима товароносимост"),
    (
        "Basic Static Load Rating C0 (N)",
        "Статична товароносимост C0 (N)",
    ),
    ("Static Radial Factor X0", "Статичен радиален коефициент X0"),
    ("Static Axial Factor Y0", "Статичен аксиален коефициент Y0"),
    ("Required Static Safety", "Изискана статична сигурност"),
    ("Requirements", "Изисквания"),
    ("Adjusted Life", "Коригиран ресурс"),
    ("Limits", "Граници"),
    ("Find", "Търсене"),
    ("Pair", "Двойка"),
    ("Source", "Източник"),
    (
        "Friction Factors (table)",
        "Коефициенти на триене (таблица)",
    ),
    (
        "Heat a Brake Sheds (table)",
        "Топлина, която спирачката отдава (таблица)",
    ),
    ("ISO Tolerance Grades (table)", "Квалитети по ISO (таблица)"),
    (
        "Bolt Core Sections (table)",
        "Сечения на сърцевината на болтове (таблица)",
    ),
    (
        "The calculator's results show their formulas",
        "Резултатите на калкулатора показват формулите си",
    ),
    ("Cast iron on cast iron", "Чугун върху чугун"),
    ("Leather on cast iron", "Кожа върху чугун"),
    ("Cork on cast iron", "Корк върху чугун"),
    (
        "Wood on cast iron (clutch)",
        "Дърво върху чугун (съединител)",
    ),
    (
        "Wood on iron (brake blocks)",
        "Дърво върху желязо (спирачни челюсти)",
    ),
    ("Steel on steel, oiled", "Стомана върху стомана, смазана"),
    (
        "Wooden blocks on iron drums shed 200 to 250 ft·lb a minute per square inch of friction surface in steady braking (Machinery's Handbook 1924 p. 570):",
        "Дървени челюсти върху железни барабани отдават 200 до 250 ft·lb в минута на квадратен инч триеща повърхнина при продължително спиране (Machinery's Handbook 1924, с. 570):",
    ),
    (
        "A short stop stores its energy in the drum first; compare the calculator's Specific Braking Power with it for repeated braking.",
        "Краткото спиране първо натрупва енергията в барабана; сравнете Специфичната спирачна мощност на калкулатора с тази стойност при многократно спиране.",
    ),
    (
        "Core section of a 60° thread from its basic profile: A3 = π/4 (d − 1.2269 P)²",
        "Сечение на сърцевината на резба 60° от основния профил: A3 = π/4 (d − 1.2269 P)²",
    ),
    (
        "Fillet: click corners where three or more rounded edges meet (a second click removes one); turn Vertices off to pick edges again",
        "Fillet: щракнете ъгли, в които се срещат три или повече закръглени ръба (второ щракване премахва ъгъла); изключете Vertices, за да избирате отново ръбове",
    ),
    (
        "Recognize Features: the part has no imported body (3D Model › Import)",
        "Recognize Features: частта няма импортирано тяло (3D Model › Import)",
    ),
    ("Feature types", "Видове елементи"),
    (
        "Holes are always searched (spec 7.7b stage 1)",
        "Отворите се търсят винаги (spec 7.7b, етап 1)",
    ),
    (
        "Rounds of one radius and chamfers of straight and circular edges (spec 7.7b stage 2)",
        "Закръгления с един радиус и фаски на прави и кръгови ръбове (spec 7.7b, етап 2)",
    ),
    ("Equal holes", "Еднакви отвори"),
    (
        "One hole and a Rectangular / Circular Pattern or a Mirror where the centres make one",
        "Един отвор и Rectangular / Circular Pattern или Mirror, където центровете образуват такъв",
    ),
    (
        "Nothing to recognise was found on the imported bodies.",
        "По импортираните тела не е намерено нищо за разпознаване.",
    ),
    ("Left alone", "Оставено"),
    ("Find Again", "Търси отново"),
    (
        "a round of varying radius or a free-form blend (not recognised yet)",
        "закръгление с променлив радиус или свободна преходна повърхнина (още не се разпознава)",
    ),
    ("it does not open onto any face", "не излиза на никоя стена"),
    (
        "it has other shapes along its bore (steps, grooves)",
        "по отвора има други форми (стъпала, канали)",
    ),
    (
        "it is entered from a curved or inclined face",
        "започва от извита или наклонена стена",
    ),
    (
        "it is not all of the import (a later feature made part of it)",
        "не е изцяло от импорта (част от него е направена от по-късен елемент)",
    ),
    (
        "it is tangent to fewer than two faces (no sharp edge to go back to)",
        "допира по-малко от две стени (няма остър ръб, към който да се върне)",
    ),
    (
        "it is tangent to more than two faces (a corner patch or a setback)",
        "допира повече от две стени (ъглова кръпка или отстъп)",
    ),
    (
        "it runs into a free-form blend (a corner patch, a variable round or a setback)",
        "стига до свободна преходна повърхнина (ъглова кръпка, променливо закръгление или отстъп)",
    ),
    (
        "a corner patch where rounds meet (not recognised yet)",
        "ъглова кръпка, където се срещат закръгления (още не се разпознава)",
    ),
    (
        "its bore does not start at the entry face",
        "отворът не започва от входната стена",
    ),
    (
        "its bottom does not match its bore",
        "дъното не отговаря на отвора",
    ),
    (
        "its counterbore is as deep as the hole",
        "зенкеровката е дълбока колкото отвора",
    ),
    ("its entry face has no name", "входната стена няма име"),
    (
        "Pockets, slots, steps and bosses with straight walls (spec 7.7b stage 3)",
        "Джобове, канали, стъпала и издатини с прави стени (spec 7.7b, етап 3)",
    ),
    (
        "What is left as a sketch + Extrude or Revolve, instead of the import (spec 7.7b stage 4)",
        "Остатъкът като скица + Extrude или Revolve, вместо импорта (spec 7.7b, етап 4)",
    ),
    (
        "the base is neither a prism nor a body of revolution (not recognised yet)",
        "основата не е нито призма, нито ротационно тяло (още не се разпознава)",
    ),
    (
        "it runs out over a curved face (not recognised yet)",
        "излиза навън през извита стена (още не се разпознава)",
    ),
    (
        "a spline edge in its outline (not recognised yet)",
        "сплайн ръб в контура му (още не се разпознава)",
    ),
    (
        "something is cut into its floor (not recognised yet)",
        "нещо е изрязано в дъното му (още не се разпознава)",
    ),
    (
        "an island in it is lower than its edge (not recognised yet)",
        "остров в него е по-нисък от ръба му (още не се разпознава)",
    ),
    ("its outline is too small", "контурът му е твърде малък"),
    ("its base face has no name", "основната стена няма име"),
    (
        "something is cut into its top (not recognised yet)",
        "нещо е изрязано в горната му стена (още не се разпознава)",
    ),
    (
        "its rails do not run along it",
        "ръбовете на допиране не вървят по него",
    ),
    (
        "its rounds end in a corner patch (a sphere where three rounds meet)",
        "закръгленията завършват с ъглова кръпка (сфера, където се срещат три закръгления)",
    ),
    (
        "its seat does not match its bore",
        "гнездото не отговаря на отвора",
    ),
    (
        "its shape along the axis is not a hole's",
        "формата по оста не е на отвор",
    ),
    (
        "its two faces are parallel (a full round)",
        "двете стени са успоредни (пълно закръгление)",
    ),
    (
        "rounds of different sizes run into one another (the order of the features is not known)",
        "закръгления с различни размери преминават едно в друго (редът на елементите не е известен)",
    ),
    ("No problems found", "Няма намерени проблеми"),
    ("No closed profile", "Няма затворен профил"),
    (
        "Two ends almost meet, so the outline is not closed and gives no profile. Close Gap ties them with a Coincident constraint.",
        "Два края почти се допират: контурът не е затворен и не дава профил. Close Gap ги свързва с ограничение Coincident.",
    ),
    (
        "An end stops just short of another curve (or a hair past it). Put End on Curve ties it to that curve; Extend runs the curve on to it.",
        "Край спира малко преди друга крива (или малко след нея). Put End on Curve го поставя върху тази крива; Extend удължава кривата до нея.",
    ),
    (
        "A chain of curves whose two ends are open bounds no area. Close Loop with a Line joins its ends, or draw the missing curves.",
        "Верига от криви с два отворени края: не огражда площ. Close Loop with a Line свързва краищата ѝ, или начертайте липсващите криви.",
    ),
    (
        "A curve sticks out of a closed region into an open end. It does not stop the profile but is left over: Trim removes it.",
        "Крива стърчи от затворена област с отворен край. Не пречи на профила, но е излишна: Trim я премахва.",
    ),
    (
        "A curve runs past the corner it should end in. Trim cuts off the part beyond the crossing.",
        "Крива продължава след ъгъла, в който трябва да свършва. Trim отрязва частта след пресечната точка.",
    ),
    (
        "A curve connected to nothing, outside every closed loop. Delete it, or connect it with sketch commands.",
        "Крива, несвързана с нищо, извън всеки затворен контур. Изтрийте я или я свържете с командите на скицата.",
    ),
    (
        "The same curve is drawn twice. Two edges between the same points can hide gaps and confuse profiles: the copy with fewer constraints is deleted.",
        "Една и съща крива е начертана два пъти. Два ръба между едни и същи точки могат да скрият пролуки и да объркат профилите: изтрива се копието с по-малко ограничения.",
    ),
    (
        "Two curves lie partly on each other. Delete the shorter one, or trim them so they only meet at their ends.",
        "Две криви частично лежат една върху друга. Изтрийте по-късата или ги отрежете така, че да се срещат само в краищата си.",
    ),
    (
        "A curve shorter than the limit (often an import artefact). It is deleted and its ends are joined.",
        "Крива, по-къса от границата (често остатък от импорт). Изтрива се и краищата ѝ се свързват.",
    ),
    (
        "A closed loop crosses itself (or a spline crosses itself). Features cannot use such a loop as one profile: repair it with the sketch commands (Trim, move the points).",
        "Затворен контур пресича сам себе си (или сплайн се самопресича). Операциите не могат да го ползват като един профил: поправете го с командите на скицата (Trim, преместване на точките).",
    ),
    (
        "Two points lie on one another but are not tied, so moving one would open the sketch. Close Gap adds the Coincident constraint.",
        "Две точки лежат една върху друга, но не са свързани: преместването на едната би отворило скицата. Close Gap добавя ограничение Coincident.",
    ),
    (
        "Some constraints repeat what others already say. Delete one of the listed constraints (each is highlighted).",
        "Някои ограничения повтарят вече зададеното от други. Изтрийте едно от изброените ограничения (всяко е осветено).",
    ),
    (
        "The constraints cannot all hold, so the sketch does not solve. Delete one of the listed constraints.",
        "Ограниченията не могат да бъдат изпълнени заедно, затова скицата не се решава. Изтрийте едно от изброените ограничения.",
    ),
    (
        "Edit Sketch: repair it with the sketch commands",
        "Edit Sketch: поправете го с командите на скицата",
    ),
    ("The shaft's overall length.", "Общата дължина на вала."),
    (
        "The shaft's mass from its sections and the density.",
        "Масата на вала от сеченията му и плътността.",
    ),
    (
        "The largest bending stress at the surface along the shaft.",
        "Най-голямото огъващо напрежение по повърхността на вала.",
    ),
    (
        "The largest shear stress from torsion at the surface.",
        "Най-голямото тангенциално напрежение от усукване по повърхността.",
    ),
    (
        "Bending and torsion combined into one stress (HMH or Tresca); compare it with the yield strength for a static check.",
        "Огъването и усукването, събрани в едно напрежение (HMH или Треска); сравнява се с границата на провлачане за статична проверка.",
    ),
    (
        "The largest bending moment along the shaft.",
        "Най-големият огъващ момент по вала.",
    ),
    (
        "The largest shear force along the shaft.",
        "Най-голямата напречна сила по вала.",
    ),
    (
        "The largest sag of the shaft's axis.",
        "Най-голямото провисване на оста на вала.",
    ),
    (
        "How far the shaft's ends turn against each other under the torque.",
        "Колко се завъртат краищата на вала един спрямо друг под въртящия момент.",
    ),
    (
        "The first whirling speed; the shaft's own bending frequency as a speed.",
        "Първата критична скорост; собствената огъвна честота на вала като обороти.",
    ),
    (
        "The force each support takes (radial in two directions, axial at the Fixed one): the bearing's load.",
        "Силата, която поема всяка опора (радиална в две посоки, аксиална при Fixed): товарът на лагера.",
    ),
    (
        "The smallest fatigue safety factor along the shaft (eq. 17) and where it is.",
        "Най-малкият коефициент на сигурност на умора по вала (ур. 17) и къде е.",
    ),
    (
        "The distance of the axes in mesh.",
        "Разстоянието между осите в зацепване.",
    ),
    (
        "m·z (transverse module for helical gears): the circles that roll on each other without shift.",
        "m·z (челен модул при косозъби колела): окръжностите, които се търкалят една по друга без корекция.",
    ),
    (
        "The tip circle's diameter (blank diameter).",
        "Диаметърът на върховата окръжност (диаметър на заготовката).",
    ),
    (
        "The root circle's diameter.",
        "Диаметърът на петовата окръжност.",
    ),
    (
        "The circle the involute unwinds from; d·cos α.",
        "Окръжността, от която се развива еволвентата; d·cos α.",
    ),
    (
        "The profile shifts used (given, or from the centre distance).",
        "Използваните корекции на профила (зададени или от междуосието).",
    ),
    (
        "The pressure angle at the operating centre distance.",
        "Ъгълът на зацепване при работното междуосие.",
    ),
    (
        "How many tooth pairs are in mesh on average.",
        "Колко двойки зъби са средно в зацепване.",
    ),
    (
        "Helical gears; how far the face width overlaps a pitch (b·tan β / pt).",
        "Косозъби колела; колко ширината на венеца надвишава една стъпка (b·tan β / pt).",
    ),
    (
        "The pinion's torque from power and speed.",
        "Въртящият момент на малкото колело от мощността и скоростта.",
    ),
    (
        "The tooth force along the pitch circle; also the shaft's load.",
        "Силата на зъба по делителната окръжност: и товар на вала.",
    ),
    (
        "The speed of the pitch circle, with the dynamic factor Kv it gives.",
        "Скоростта на делителната окръжност и динамичният коефициент Kv, който дава.",
    ),
    (
        "Each gear's tooth-root bending stress with its geometry factor J and the safety against the allowable stress.",
        "Огъващото напрежение в основата на зъба на всяко колело с геометричния му коефициент J и сигурността спрямо допустимото напрежение.",
    ),
    (
        "The surface (pitting) life of a single tooth at 90 % reliability.",
        "Дълготрайността на повърхността (питинг) на един зъб при 90 % надеждност.",
    ),
    (
        "Gear 1's surface life (all its teeth) at the reliability chosen.",
        "Дълготрайността на повърхността на колело 1 (всичките му зъби) при избраната надеждност.",
    ),
    (
        "Why the surface life cannot be computed.",
        "Защо дълготрайността на повърхността не може да се изчисли.",
    ),
    (
        "The key's width and height and the grooves' depths for the shaft diameter.",
        "Ширината и височината на шпонката и дълбочините на каналите за диаметъра на вала.",
    ),
    (
        "The torque as a force at the shaft's surface.",
        "Въртящият момент като сила на повърхността на вала.",
    ),
    (
        "The length the key bears on (l − b with rounded ends).",
        "Дължината, по която шпонката носи (l − b при заоблени краища).",
    ),
    (
        "The key's shear stress across its width.",
        "Тангенциалното напрежение на шпонката по ширината ѝ.",
    ),
    (
        "The pressure on the part of the key standing in the hub.",
        "Налягането върху частта от шпонката в главината.",
    ),
    (
        "The shortest length of the standard series whose pressure is allowed.",
        "Най-късата дължина от стандартния ред, при която налягането е допустимо.",
    ),
    (
        "The one radial load that gives the bearing the same life as its radial and axial loads together.",
        "Единственият радиален товар, който дава на лагера същата дълготрайност като радиалния и аксиалния товар заедно.",
    ),
    (
        "The life 90 % of bearings reach, in million revolutions and hours.",
        "Дълготрайността, която достигат 90 % от лагерите, в милиони обороти и часове.",
    ),
    (
        "The load rating needed for the required life and reliability.",
        "Товароносимостта, нужна за изискваните дълготрайност и надеждност.",
    ),
    (
        "The life at the required reliability with the adjustment factors.",
        "Дълготрайността при изискваната надеждност с коригиращите коефициенти.",
    ),
    (
        "The force per millimetre of deflection.",
        "Силата на милиметър деформация.",
    ),
    (
        "How far the working load compresses the spring.",
        "Колко работният товар свива пружината.",
    ),
    (
        "The length under the working load.",
        "Дължината под работния товар.",
    ),
    (
        "The length with every coil touching.",
        "Дължината, когато всички навивки се допират.",
    ),
    (
        "The wire's shear stress at the working load.",
        "Тангенциалното напрежение в телта при работния товар.",
    ),
    (
        "How far the spring may go before reaching the allowed stress.",
        "Колко може да се свие пружината до допустимото напрежение.",
    ),
    (
        "The tensile strength of the shaft's material, from a tensile test or the material's sheet. The surface factor charts are read with it.",
        "Якостта на опън на материала на вала, от опит на опън или от листа на материала. С нея се отчитат диаграмите на коефициента на повърхността.",
    ),
    (
        "The stress where the material starts to yield. The steady torque term of the fatigue equation divides by it.",
        "Напрежението, при което материалът започва да тече. Членът на постоянния въртящ момент в уравнението на умора се дели на него.",
    ),
    (
        "The endurance limit of a small polished specimen in rotating bending; the factors ka … ki reduce it to the real shaft's limit σf.",
        "Границата на умора на малък полиран образец при въртящо огъване; коефициентите ka … ki я намаляват до границата σf на истинския вал.",
    ),
    (
        "The material's stiffness in tension and bending; only the deflections, slopes and the critical speed depend on it, not the stresses.",
        "Коравината на материала на опън и огъване; от нея зависят само провисванията, наклоните и критичната скорост, не напреженията.",
    ),
    (
        "The shear modulus; the angle of twist depends on it.",
        "Модулът на хлъзгане; от него зависи ъгълът на усукване.",
    ),
    (
        "The material's density: the mass, the own weight as a load and the critical speed.",
        "Плътността на материала: масата, собственото тегло като товар и критичната скорост.",
    ),
    (
        "Whether the steel is hardened above 200 Brinell; the keyway's fatigue factor (RP-1123 Table V) is lower for hardened steels, whose notch sensitivity is higher.",
        "Дали стоманата е закалена над 200 по Бринел; коефициентът на умора на шпонковия канал (RP-1123, табл. V) е по-нисък за закалени стомани, които са по-чувствителни към концентратори.",
    ),
    (
        "Two flats across a cylinder section, parallel to each other, so a spanner can hold or turn the shaft; cut into the model as an Extrude Cut through both sides.",
        "Две успоредни плоскости напречно на цилиндричен участък, за да се хване или завърти валът с гаечен ключ; изрязват се в модела с Extrude Cut от двете страни.",
    ),
    (
        "The distance between the two flats (the spanner size); the calculation takes the circle of this diameter where the flats are.",
        "Разстоянието между двете плоскости (размерът на ключа); изчислението приема кръг с този диаметър там, където са плоскостите.",
    ),
    (
        "Where the flats begin, measured from the section's start (its left end in the picture).",
        "Откъде започват плоскостите, мерено от началото на участъка (левия му край на чертежа).",
    ),
    (
        "How long the flats are along the axis.",
        "Колко дълги са плоскостите по оста.",
    ),
    (
        "A hole on the axis through the whole shaft (for oil, a pull rod, wiring or less weight); the calculation takes the hollow section, as for the bores (RP-1123 eq. 4).",
        "Отвор по оста през целия вал (за масло, теглич, кабели или по-малко тегло); изчислението приема кухото сечение, както при отворите в краищата (RP-1123, ур. 4).",
    ),
    (
        "Adds the shaft's own weight as a load spread along it (gravity along the load angle 0).",
        "Добавя собственото тегло на вала като товар, разпределен по него (гравитацията по ъгъл на товара 0).",
    ),
    (
        "How many pieces the beam calculation cuts the shaft into; the curves and maxima are read at their ends.",
        "На колко части изчислението на гредата разделя вала; кривите и максимумите се отчитат в краищата им.",
    ),
    (
        "How bending and torsional stress are combined into one; HMH (distortion energy, von Mises) or Tresca–Guest (maximum shear).",
        "Как огъващото и усукващото напрежение се събират в едно: HMH (енергия на формоизменението, фон Мизес) или Треска–Гест (максимално тангенциално).",
    ),
    (
        "Reduces the fatigue limit for the surface finish; rough surfaces start cracks earlier. Read it from RP-1123 Fig. 3 for the finish and σu.",
        "Намалява границата на умора според обработката на повърхността: грапавите повърхности пукат по-рано. Отчита се от RP-1123, фиг. 3, за обработката и σu.",
    ),
    (
        "The share of shafts that must survive; the fatigue limit scatters about 8 % (one standard deviation), so higher reliability takes a lower limit.",
        "Делът валове, които трябва да издържат; границата на умора се разсейва с около 8 % (едно стандартно отклонение), затова по-висока надеждност изисква по-ниска граница.",
    ),
    (
        "Reduces the fatigue limit for a hot shaft.",
        "Намалява границата на умора за горещ вал.",
    ),
    (
        "The product of the remaining factors of eq. 19: press fit (fretting under a hub), residual stresses, corrosion and others.",
        "Произведението на останалите коефициенти на уравнение 19: пресова сглобка (фретинг под главината), остатъчни напрежения, корозия и други.",
    ),
    (
        "The theoretical stress concentration of the worst notch (shoulder fillet, groove, cross hole); ke follows from it and q.",
        "Теоретичният коефициент на концентрация на най-лошия концентратор (радиус на рамото, канал, напречен отвор); ke следва от него и q.",
    ),
    (
        "How much of Kt the material feels; 0 none, 1 all of it. Read it from RP-1123 Fig. 5 for the notch radius and the steel.",
        "Каква част от Kt усеща материалът: 0 никаква, 1 цялата. Отчита се от RP-1123, фиг. 5, за радиуса на концентратора и стоманата.",
    ),
    (
        "The fatigue safety factor the shaft must reach at its weakest place.",
        "Коефициентът на сигурност на умора, който валът трябва да достигне в най-слабото си място.",
    ),
    (
        "A radial support (a bearing) at a place along the shaft. Fixed also takes the axial load, Free only radial load. Put it at the bearing's middle.",
        "Радиална опора (лагер) на място по вала. Fixed поема и аксиалния товар, Free само радиален. Поставя се в средата на лагера.",
    ),
    (
        "A radial force at a place, its direction in the cross-section by the angle: a gear's tooth force, a belt's pull, a weight.",
        "Радиална сила на място по вала, посоката ѝ в сечението е дадена с ъгъла: сила от зъбно колело, опън на ремък, тежест.",
    ),
    (
        "A force along the axis (a helical gear's thrust, a preload), taken by the Fixed support.",
        "Сила по оста (аксиалната сила на косозъбо колело, предварително натягане), поемана от опората Fixed.",
    ),
    (
        "A load spread over a length of the shaft, its direction by the angle.",
        "Товар, разпределен по дължина на вала, посоката му е дадена с ъгъла.",
    ),
    (
        "A torque entering the shaft at one place and leaving at another (the pair sums to zero): the transmitted power.",
        "Въртящ момент, който влиза във вала на едно място и излиза на друго (двата се уравновесяват): предаваната мощност.",
    ),
    (
        "A moment at a place, bending the shaft in the plane of its angle: a helical gear's thrust acting at its pitch radius.",
        "Момент на място по вала, огъващ го в равнината на ъгъла си: аксиалната сила на косозъбо колело на делителния му радиус.",
    ),
    (
        "Which value follows from the others; Center Distance from module and teeth, or the unit corrections from a given centre distance.",
        "Коя стойност следва от другите: Center Distance от модула и зъбите, или корекциите от зададено междуосие.",
    ),
    (
        "The angle of the rack's flank (the line of action): it sets the tooth's shape for both gears.",
        "Ъгълът на профила на рейката (линията на зацепване): определя формата на зъба и на двете колела.",
    ),
    (
        "The teeth's angle to the axis; 0 for spur gears. The transverse module grows to mn / cos β.",
        "Ъгълът на зъбите спрямо оста; 0 за правозъби колела. Челният модул нараства до mn / cos β.",
    ),
    (
        "The tooth size; the pitch diameter is m·z, the tooth height about 2.25·m.",
        "Размерът на зъба; делителният диаметър е m·z, височината на зъба около 2.25·m.",
    ),
    (
        "The ratio z2 / z1 you aim at.",
        "Предавателното число z2 / z1, към което се стремите.",
    ),
    (
        "The distance between the shafts; with Design Guide Total Unit Correction the shifts follow from it.",
        "Разстоянието между валовете; с Design Guide Total Unit Correction корекциите следват от него.",
    ),
    (
        "What is made for the first gear; Component (a part placed in the assembly), Feature (the teeth cut into the picked part), No Model (calculation only, no BOM row) or Existing (the picked part is the gear).",
        "Какво се създава за първото колело: Component (детайл в сглобката), Feature (зъбите се изрязват в избрания детайл), No Model (само изчисление, без ред в спецификацията) или Existing (избраният детайл е колелото).",
    ),
    (
        "Create New cuts the key's groove into the picked shaft; Select Existing places the key in a groove the shaft has (its +X side); No Groove cuts nothing.",
        "Create New изрязва канала на шпонката в избрания вал; Select Existing поставя шпонката в канал, който валът вече има (от страната на +X); No Groove не изрязва нищо.",
    ),
    (
        "Create New cuts the groove through the picked hub's bore; Select Existing and No Groove leave the hub as it is.",
        "Create New изрязва канала през отвора на избраната главина; Select Existing и No Groove оставят главината както е.",
    ),
    (
        "Runs the key and its groove from the start plane the other way along the shaft.",
        "Шпонката и каналът ѝ тръгват от началната равнина в обратна посока по вала.",
    ),
    (
        "What is made for the second gear.",
        "Какво се създава за второто колело.",
    ),
    ("The pinion's teeth.", "Зъбите на малкото колело."),
    (
        "What meshes with gear 1; another external gear, or a rack (a straight bar of teeth: rack and pinion turns the pinion's rotation into a straight motion, π·d1 of rack per turn).",
        "Какво зацепва с колело 1: друго външно колело или зъбна рейка (права лента със зъби: рейка и зъбно колело превръщат въртенето в праволинейно движение, π·d1 рейка на оборот).",
    ),
    (
        "The rack's length; it is made of whole pitches (π·m each), so the built length is the nearest n·π·m, each end in the middle of a tooth space.",
        "Дължината на рейката; тя е от цели стъпки (π·m всяка), затова построената дължина е най-близкото n·π·m, всеки край в средата на междузъбие.",
    ),
    (
        "The rack's overall height, from its back to the tips of its teeth (the teeth are 2.25·m deep).",
        "Общата височина на рейката, от гърба до върховете на зъбите (зъбите са дълбоки 2,25·m).",
    ),
    (
        "Drawn to scale; click a dimension to change it",
        "В мащаб; щракнете размер, за да го промените",
    ),
    ("Supports", "Опори"),
    ("Torque", "Усукващ момент"),
    ("Delete", "Изтрий"),
    ("Fixed Support", "Неподвижна опора"),
    ("Free Support", "Подвижна опора"),
    ("Restraint", "Запъване"),
    ("Axial Force", "Осова сила"),
    ("Continuous Load", "Разпределено натоварване"),
    ("Bending Moment", "Огъващ момент"),
    (
        "Adds it at the beam's middle",
        "Добавя го в средата на гредата",
    ),
    ("Graph", "Графика"),
    (
        "Shear Force, vertical plane",
        "Срязваща сила, вертикална равнина",
    ),
    (
        "Bending Moment, vertical plane",
        "Огъващ момент, вертикална равнина",
    ),
    (
        "Deflection Angle, vertical plane",
        "Ъгъл на провисване, вертикална равнина",
    ),
    (
        "Deflection, vertical plane",
        "Провисване, вертикална равнина",
    ),
    (
        "Shear Force, horizontal plane",
        "Срязваща сила, хоризонтална равнина",
    ),
    (
        "Bending Moment, horizontal plane",
        "Огъващ момент, хоризонтална равнина",
    ),
    (
        "Deflection Angle, horizontal plane",
        "Ъгъл на провисване, хоризонтална равнина",
    ),
    (
        "Deflection, horizontal plane",
        "Провисване, хоризонтална равнина",
    ),
    ("Beams and Columns", "Греди и колони"),
    (
        "Click to type the value",
        "Щракнете, за да въведете стойността",
    ),
    (
        "The wheel's teeth; z2 / z1 is the ratio.",
        "Зъбите на голямото колело; z2 / z1 е предавателното число.",
    ),
    (
        "Profile shift of gear 1 in modules; the rack is moved out (+) or in (−) while generating the teeth.",
        "Корекция (изместване) на профила на колело 1 в модули; рейката се отдалечава (+) или приближава (−) при нарязването на зъбите.",
    ),
    (
        "Profile shift of gear 2 in modules.",
        "Корекция на профила на колело 2 в модули.",
    ),
    (
        "The width of gear 1's teeth.",
        "Ширината на зъбите на колело 1.",
    ),
    (
        "The module at the gears' outer (back) end: pitch diameter = module × teeth there; the teeth shrink towards the apex.",
        "Модулът при външния (задния) край на колелата: делителният диаметър там = модул × зъби; зъбите намаляват към върха на конуса.",
    ),
    (
        "Chosen for strength like a spur gear's; standard series 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10 mm.",
        "Избира се по якост както при цилиндрично колело; стандартен ред 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10 mm.",
    ),
    (
        "Too small; the teeth break in bending.",
        "Твърде малък: зъбите се чупят при огъване.",
    ),
    (
        "Too large; large, heavy gears for the load.",
        "Твърде голям: големи и тежки колела за товара.",
    ),
    (
        "The angle between the two shafts; the pitch cones' angles add up to it.",
        "Ъгълът между двата вала; ъглите на делителните конуси дават сбор равен на него.",
    ),
    (
        "90° for most right-angle drives; any angle between 5° and 175° is possible.",
        "90° за повечето ъглови предавки; възможен е всеки ъгъл между 5° и 175°.",
    ),
    (
        "The length of the teeth along the cone, measured from the back end towards the apex.",
        "Дължината на зъбите по конуса, от задния край към върха.",
    ),
    (
        "Up to a third of the cone distance R and up to 10 modules.",
        "До една трета от конусното разстояние R и до 10 модула.",
    ),
    (
        "Too narrow; high bending stress, short life.",
        "Твърде тясно: голямо огъвно напрежение, кратък живот.",
    ),
    (
        "Too wide; the small end's teeth become tiny and carry little; the load gathers at one end.",
        "Твърде широко: зъбите при малкия край стават много малки и носят малко; товарът се събира в единия край.",
    ),
    (
        "The pinion's teeth (gear 1).",
        "Зъбите на малкото колело (колело 1).",
    ),
    (
        "16 or more for 20° gears; the virtual teeth z / cos γ decide undercut.",
        "16 или повече при 20°; подрязването се определя от приведените зъби z / cos γ.",
    ),
    (
        "Too few; the teeth are undercut and weak.",
        "Твърде малко: зъбите са подрязани и слаби.",
    ),
    (
        "The gear's teeth (gear 2); the ratio is z2 / z1.",
        "Зъбите на голямото колело (колело 2); предавателното отношение е z2 / z1.",
    ),
    (
        "The ratio of a bevel pair rarely exceeds 6.",
        "Предавателното отношение на конична двойка рядко е над 6.",
    ),
    (
        "Whether OK models the pinion as a part (Component), as a feature of a picked part (Feature) or not at all (No Model).",
        "Дали OK моделира малкото колело като детайл (Component), като елемент в избран детайл (Feature) или изобщо не (No Model).",
    ),
    (
        "Whether OK models the gear as a part (Component), as a feature of a picked part (Feature) or not at all (No Model).",
        "Дали OK моделира колелото като детайл (Component), като елемент в избран детайл (Feature) или изобщо не (No Model).",
    ),
    ("Component.", "Component."),
    (
        "The power the pair transmits, at the pinion.",
        "Мощността, която предава двойката, при малкото колело.",
    ),
    (
        "The motor's rated power times the service factor of the machine.",
        "Номиналната мощност на двигателя по експлоатационния коефициент на машината.",
    ),
    (
        "The pinion's speed; with the power it gives the torque and the life in hours.",
        "Оборотите на малкото колело; с мощността дават въртящия момент и живота в часове.",
    ),
    (
        "The motor's speed, or the speed of the shaft the pinion sits on.",
        "Оборотите на двигателя или на вала, на който е малкото колело.",
    ),
    (
        "The worm's axial module, equal to the worm gear's transverse module: the axial pitch is π m.",
        "Аксиалният модул на червяка, равен на челния модул на червячното колело: аксиалната стъпка е π m.",
    ),
    (
        "Standard series 1, 1.25, 1.6, 2, 2.5, 3.15, 4, 5, 6.3, 8, 10 mm.",
        "Стандартен ред 1, 1.25, 1.6, 2, 2.5, 3.15, 4, 5, 6.3, 8, 10 mm.",
    ),
    (
        "Too small; the gear's teeth break in bending.",
        "Твърде малък: зъбите на колелото се чупят при огъване.",
    ),
    (
        "Too large; a large drive for the load.",
        "Твърде голям: голяма предавка за товара.",
    ),
    (
        "The flank angle of the worm's thread in its axial section.",
        "Ъгълът на профила на нишката на червяка в аксиалното сечение.",
    ),
    (
        "20°; 25° or 30° for lead angles above about 25°.",
        "20°; 25° или 30° при ъгъл на подема над около 25°.",
    ),
    (
        "The worm's pitch diameter in modules, d1 = q·m; with the starts it sets the lead angle (tan γ = z1 / q).",
        "Делителният диаметър на червяка в модули, d1 = q·m; с броя на нишките определя ъгъла на подема (tan γ = z1 / q).",
    ),
    (
        "8 to 16; smaller is more efficient, larger makes a stiffer worm.",
        "8 до 16; по-малък дава по-висок к.п.д., по-голям — по-корав червяк.",
    ),
    (
        "Too small; a thin worm that bends under the tooth forces.",
        "Твърде малък: тънък червяк, който се огъва от силите в зацепването.",
    ),
    (
        "Too large; a small lead angle, more sliding and lower efficiency (it may self-lock).",
        "Твърде голям: малък ъгъл на подема, повече хлъзгане и по-нисък к.п.д. (може да се самозаключва).",
    ),
    (
        "Whether OK models the worm as a part (Component), as a feature of a picked part (Feature) or not at all (No Model).",
        "Дали OK моделира червяка като детайл (Component), като елемент в избран детайл (Feature) или изобщо не (No Model).",
    ),
    (
        "The threads of the worm; one turn of the worm moves the gear by this many teeth.",
        "Броят нишки на червяка; един оборот на червяка завърта колелото с толкова зъба.",
    ),
    (
        "1 for large ratios and self-locking drives, 2–4 for efficiency.",
        "1 за големи предавателни отношения и самозаключващи предавки, 2–4 за по-висок к.п.д.",
    ),
    (
        "One start; a large ratio, low efficiency, often self-locking.",
        "Една нишка: голямо предавателно отношение, нисък к.п.д., често самозаключване.",
    ),
    (
        "Many starts; efficient but a small ratio.",
        "Много нишки: висок к.п.д., но малко предавателно отношение.",
    ),
    (
        "The hand of the worm's thread (and of the gear's teeth); it decides which way the gear turns.",
        "Посоката на нишката на червяка (и на зъбите на колелото); определя накъде се върти колелото.",
    ),
    ("Right.", "Дясна."),
    (
        "The length of the worm's thread; 0 takes the usual (11 + 0.06·z2)·m, rounded up to whole axial pitches.",
        "Дължината на нарязаната част на червяка; 0 взема обичайната (11 + 0.06·z2)·m, закръглена нагоре до цели аксиални стъпки.",
    ),
    ("0 (the usual length).", "0 (обичайната дължина)."),
    (
        "Too short; fewer teeth in mesh, the load on one tooth grows.",
        "Твърде къс: по-малко зъби в зацепване, товарът на един зъб расте.",
    ),
    (
        "Whether OK models the worm gear as a part (Component), as a feature of a picked part (Feature) or not at all (No Model).",
        "Дали OK моделира червячното колело като детайл (Component), като елемент в избран детайл (Feature) или изобщо не (No Model).",
    ),
    (
        "The worm gear's teeth; the ratio is z2 / z1.",
        "Зъбите на червячното колело; предавателното отношение е z2 / z1.",
    ),
    (
        "28 or more (fewer need a larger pressure angle).",
        "28 или повече (при по-малко е нужен по-голям ъгъл на профила).",
    ),
    (
        "Too few; the teeth are undercut.",
        "Твърде малко: зъбите са подрязани.",
    ),
    (
        "The width of the worm gear.",
        "Ширината на червячното колело.",
    ),
    (
        "About 0.75 of the worm's tip diameter.",
        "Около 0.75 от външния диаметър на червяка.",
    ),
    (
        "Too narrow; high bending stress.",
        "Твърде тясно: голямо огъвно напрежение.",
    ),
    (
        "Wider than the worm's pitch diameter: its corners cannot touch the worm.",
        "По-широко от делителния диаметър на червяка: краищата му не могат да докоснат червяка.",
    ),
    (
        "The power at the worm (the input).",
        "Мощността на червяка (входът).",
    ),
    (
        "The worm's speed; the gear turns z2 / z1 times slower.",
        "Оборотите на червяка; колелото се върти z2 / z1 пъти по-бавно.",
    ),
    (
        "The motor's speed, 750–3000 rpm.",
        "Оборотите на двигателя, 750–3000 об/мин.",
    ),
    (
        "The friction between the worm's thread and the gear's teeth; it decides the efficiency and self-locking.",
        "Триенето между нишката на червяка и зъбите на колелото; определя к.п.д. и самозаключването.",
    ),
    (
        "0.03–0.05 for a hardened, ground steel worm on a bronze gear, well lubricated, at a few m/s of sliding; 0.08–0.1 slow or poorly lubricated.",
        "0.03–0.05 за закален шлифован стоманен червяк с бронзово колело, добре смазани, при няколко m/s хлъзгане; 0.08–0.1 при бавно движение или лошо мазане.",
    ),
    (
        "Higher; lower efficiency, more heat; the drive locks itself sooner.",
        "По-голямо: по-нисък к.п.д., повече топлина; предавката се самозаключва по-лесно.",
    ),
    (
        "The bending stress the worm gear's material takes in the tooth's root.",
        "Огъвното напрежение, което материалът на червячното колело понася в основата на зъба.",
    ),
    (
        "Tin bronze 50–80 MPa, cast iron 40–60 MPa.",
        "Калаен бронз 50–80 MPa, чугун 40–60 MPa.",
    ),
    (
        "From the bearing chosen in the list",
        "От лагера, избран в списъка",
    ),
    (
        "The cone distance follows from module, teeth and shaft angle",
        "Конусното разстояние следва от модула, зъбите и ъгъла между валовете",
    ),
    (
        "The pitch diameters follow from module and teeth",
        "Делителните диаметри следват от модула и зъбите",
    ),
    (
        "The centre distance follows from module, q and the gear's teeth",
        "Междуосието следва от модула, q и зъбите на колелото",
    ),
    (
        "The key's section b × h follows from the shaft's diameter (DIN 6885)",
        "Сечението на шпонката b × h следва от диаметъра на вала (DIN 6885)",
    ),
    (
        "The width of gear 2's teeth.",
        "Ширината на зъбите на колело 2.",
    ),
    (
        "The power the pair transmits.",
        "Мощността, която предава двойката.",
    ),
    (
        "The pinion's (gear 1's) speed.",
        "Скоростта на малкото колело (колело 1).",
    ),
    (
        "The gears' manufacturing quality; the dynamic factor Kv of RP-1152 Fig. 25 follows from it and the pitch-line velocity.",
        "Качеството на изработка на колелата; динамичният коефициент Kv от RP-1152, фиг. 25, следва от него и от периферната скорост.",
    ),
    (
        "Takes the tooth load at the tip instead of at the highest point of single-tooth contact (where it really acts on accurate gears).",
        "Прилага товара на зъба във върха му вместо в най-високата точка на еднозъбото зацепване (където действа при точни колела).",
    ),
    (
        "The bending geometry factor of a helical gear; for spur gears J is laid out from the tooth and this value is not used.",
        "Геометричният коефициент на огъване на косозъбо колело; за правозъби J се получава от самия зъб и тази стойност не се използва.",
    ),
    (
        "Raises the nominal load for shocks from the driving and the driven machine (RP-1152 Table 8).",
        "Увеличава номиналния товар заради ударите от задвижващата и задвижваната машина (RP-1152, табл. 8).",
    ),
    (
        "Raises the load for its uneven spread across the face (shaft deflection, misalignment), RP-1152 Table 9.",
        "Увеличава товара заради неравномерното му разпределение по ширината (провисване на валовете, несъосност), RP-1152, табл. 9.",
    ),
    (
        "The bending stress the gear's material may take for the life required.",
        "Огъващото напрежение, което материалът на колелото може да поеме за изискваната дълготрайност.",
    ),
    (
        "Scales the NASA surface life for the material; 1 for the vacuum-melted AISI 9310 steel of the NASA tests.",
        "Мащабира дълготрайността на повърхността по NASA според материала: 1 за вакуумно претопената стомана AISI 9310 от изпитванията на NASA.",
    ),
    (
        "The share of gears that must reach the life shown.",
        "Делът колела, които трябва да достигнат показаната дълготрайност.",
    ),
    (
        "The standard of the key's sizes.",
        "Стандартът на размерите на шпонката.",
    ),
    (
        "The shaft groove's ends: rounded (form A, end-milled) or square (form B, side-milled). A rounded key bears only over l − b.",
        "Краищата на канала във вала: заоблени (форма A, челна фреза) или прави (форма B, дискова фреза). Заоблена шпонка носи само по l − b.",
    ),
    (
        "One key, or two opposite each other (each carries less than half: 0.75 of twice one key is counted).",
        "Една шпонка или две една срещу друга (всяка носи по-малко от половината: отчита се 0.75 от двойния товар на една).",
    ),
    (
        "The torque the key carries.",
        "Въртящият момент, който носи шпонката.",
    ),
    (
        "The shaft's diameter at the key; it decides the key's size b × h from the standard (taken from the picked cylinder).",
        "Диаметърът на вала при шпонката; от него стандартът дава размера b × h (взема се от избрания цилиндър).",
    ),
    ("The key's overall length.", "Общата дължина на шпонката."),
    (
        "The shear stress the key's steel may take.",
        "Тангенциалното напрежение, което стоманата на шпонката може да поеме.",
    ),
    (
        "The pressure the weakest of key, shaft and hub may take on the key's side.",
        "Налягането, което най-слабото от шпонка, вал и главина може да поеме по страната на шпонката.",
    ),
    (
        "The bearing's bore = the shaft's diameter there (taken from the picked cylinder).",
        "Отворът на лагера = диаметърът на вала там (взема се от избрания цилиндър).",
    ),
    (
        "The bearing's outside diameter (the housing's bore).",
        "Външният диаметър на лагера (отворът на корпуса).",
    ),
    ("The bearing's width.", "Ширината на лагера."),
    (
        "Which bearings the library lists; radial ball, radial roller or thrust bearings.",
        "Кои лагери показва библиотеката: радиални сачмени, радиални ролкови или аксиални.",
    ),
    (
        "Ball (life exponent 3) or roller (10/3) for the life calculation.",
        "Сачмен (показател 3) или ролков (10/3) за изчислението на дълготрайността.",
    ),
    (
        "The radial load on the bearing; the shaft's support reaction there.",
        "Радиалният товар на лагера: реакцията на опората на вала там.",
    ),
    (
        "The axial load on the bearing.",
        "Аксиалният товар на лагера.",
    ),
    (
        "The speed of the bearing's rotating ring.",
        "Скоростта на въртящия се пръстен на лагера.",
    ),
    (
        "The load at which 90 % of bearings reach one million revolutions: the bearing's capacity, from its maker's catalogue.",
        "Товарът, при който 90 % от лагерите достигат един милион оборота: товароносимостта на лагера, от каталога на производителя.",
    ),
    (
        "Weights the radial load in the equivalent load Fe = X·Fr + Y·Fa.",
        "Тежестта на радиалния товар в еквивалентния товар Fe = X·Fr + Y·Fa.",
    ),
    (
        "Weights the axial load in Fe.",
        "Тежестта на аксиалния товар във Fe.",
    ),
    (
        "RP-1105 §12.5: material, processing, lubrication, speed and misalignment factors multiplying L10.",
        "RP-1105 §12.5: коефициенти за материал, обработка, мазане, скорост и несъосност, умножаващи L10.",
    ),
    (
        "The share of bearings that must reach the life.",
        "Делът лагери, които трябва да достигнат дълготрайността.",
    ),
    (
        "The hours the bearing must run.",
        "Часовете, които лагерът трябва да работи.",
    ),
    (
        "The wire's diameter: rate and stress depend on it strongly (rate ∝ d⁴, stress ∝ 1 / d³).",
        "Диаметърът на телта: коравината и напрежението силно зависят от него (коравина ∝ d⁴, напрежение ∝ 1 / d³).",
    ),
    (
        "The coil's outside diameter; the mean diameter D = Do − d.",
        "Външният диаметър на навивката; средният диаметър е D = Do − d.",
    ),
    (
        "The spring's length without load.",
        "Дължината на пружината без товар.",
    ),
    (
        "The coils that spring (the inactive end coils are added by the Ends).",
        "Работните навивки (неработните крайни навивки се добавят според Ends).",
    ),
    (
        "How the ends are made; closed and ground, closed, or open. Closed ends add one inactive coil each.",
        "Как са направени краищата: затворени и шлифовани, затворени или отворени. Затворените краища добавят по една неработна навивка.",
    ),
    (
        "The load the spring carries in its working position.",
        "Товарът, който пружината носи в работното си положение.",
    ),
    (
        "The wire's shear modulus; the rate is proportional to it.",
        "Модулът на хлъзгане на телта; коравината е пропорционална на него.",
    ),
    (
        "The shear stress the wire may take; 0 takes the source's safe stress for steel wire, eq. 12 (275.8 + 2627 / d).",
        "Тангенциалното напрежение, което телта може да поеме; 0 взема безопасното напрежение на източника за стоманена тел, ур. 12 (275.8 + 2627 / d).",
    ),
    ("Explanations", "Обяснения"),
    ("Method", "Метод"),
    ("Formulas", "Формули"),
    ("Typical", "Обичайно"),
    (
        "Click a ? beside a field, or a result, to read about it here",
        "Щракнете ? до поле или резултат, за да прочетете за него тук",
    ),
    (
        "Place: click in the view to place an occurrence (on a component or the XY plane); right-click for OK, Place Grounded at Origin or a 90° turn; Esc ends",
        "Place: щракнете в изгледа, за да поставите екземпляр (върху компонент или в равнината XY); десен бутон за OK, Place Grounded at Origin или завъртане на 90°; Esc приключва",
    ),
    (
        "Free Move: drag a component in the view plane (grounded ones too); Esc ends",
        "Free Move: влачете компонент в равнината на изгледа (и фиксираните); Esc приключва",
    ),
    (
        "Free Rotate: click the component to turn; Esc ends",
        "Free Rotate: щракнете компонента, който да завъртите; Esc приключва",
    ),
    (
        "Free Rotate: drag inside the circle to turn freely, on its rim to turn in the screen plane; click another component to switch; Esc ends",
        "Free Rotate: влачете вътре в окръжността за свободно завъртане, по ръба ѝ — в равнината на екрана; щракнете друг компонент, за да смените; Esc приключва",
    ),
    (
        "The assembly is empty. Assemble > Place (P) puts a part of the project in it",
        "Сглобяването е празно. Assemble > Place (P) поставя детайл от проекта",
    ),
    (
        "Part Priority: click a part, also one inside a subassembly, to select it (Ctrl adds); right-click for its commands",
        "Part Priority: щракнете детайл, също и вътре в подсглобка, за да го изберете (Ctrl добавя); десен бутон за командите му",
    ),
    (
        "Feature Priority: click a feature of a component to select it (Ctrl adds); right-click for Appearance, Constrain, Measure",
        "Feature Priority: щракнете елемент на компонент, за да го изберете (Ctrl добавя); десен бутон за Appearance, Constrain, Measure",
    ),
    (
        "Select Faces and Edges: click a face or an edge of a component (Ctrl adds); right-click for Appearance, Constrain, Measure",
        "Select Faces and Edges: щракнете лице или ръб на компонент (Ctrl добавя); десен бутон за Appearance, Constrain, Measure",
    ),
    (
        "Click a component to select it (Ctrl adds), drag one that is not grounded to move it; double-click opens its part",
        "Щракнете компонент, за да го изберете (Ctrl добавя), влачете нефиксиран, за да го преместите; двойно щракване отваря детайла му",
    ),
    (
        "Project Geometry: click points or curves of earlier sketches, or model edges and faces, to project them (Shift: as construction; Ctrl: an edge's whole loop; Esc or right-click > Done ends)",
        "Project Geometry: щракнете точки или криви от по-ранни скици или ръбове и лица на модела, за да ги проектирате (Shift: като construction; Ctrl: целият контур на ръба; Esc или десен клик > Done спира)",
    ),
    (
        "Replace Reference: click the new source (a point, curve or edge of the same kind; Esc cancels)",
        "Replace Reference: щракнете новия източник (точка, крива или ръб от същия вид; Esc отказва)",
    ),
    (
        "Pattern: click the solids to copy (none: all), then the next selector",
        "Pattern: щракнете телата за копиране (без избор: всички), после следващия избор",
    ),
    (
        "Pattern: click a face of each feature to copy (or its browser row); a second click drops it",
        "Pattern: щракнете стена на всяка операция за копиране (или реда ѝ в дървото); втори клик я маха",
    ),
    (
        "Rectangular Pattern: click a straight edge or a plane for Direction 1 (a curve or curved edge: along it), set count and spacing, then OK",
        "Rectangular Pattern: щракнете прав ръб или равнина за Direction 1 (крива или крив ръб: по нея), задайте брой и стъпка, после OK",
    ),
    (
        "Rectangular Pattern: click a straight edge or a plane for Direction 2 (optional; a curve: along it), then OK",
        "Rectangular Pattern: щракнете прав ръб или равнина за Direction 2 (по избор; крива: по нея), после OK",
    ),
    (
        "3D Line: click a model vertex, a work point, a face, a point of the sketch or a place on the drawing plane, or type X / Y / Z and Add Point",
        "3D Line: щракнете връх, работна точка, стена, точка от скицата или място в равнината на чертане, или въведете X / Y / Z и Add Point",
    ),
    (
        "3D Point: click a model vertex, a work point, a face or a place on the drawing plane, or type X / Y / Z",
        "3D Point: щракнете връх, работна точка, стена или място в равнината на чертане, или въведете X / Y / Z",
    ),
    (
        "Bend: click the corner point of two lines (the radius is in the panel)",
        "Bend: щракнете ъгловата точка на две линии (радиусът е в панела)",
    ),
    (
        "Coincident: click two points of the 3D sketch",
        "Coincident: щракнете две точки от 3D скицата",
    ),
    (
        "Parallel: click two lines of the 3D sketch",
        "Parallel: щракнете две линии от 3D скицата",
    ),
    (
        "Perpendicular: click two lines of the 3D sketch",
        "Perpendicular: щракнете две линии от 3D скицата",
    ),
    (
        "3D Arc: click the start, the end, then a point on the arc (vertices, work points, faces or points of the sketch)",
        "3D Arc: щракнете началото, края, после точка от дъгата (върхове, работни точки, стени или точки от скицата)",
    ),
    (
        "3D Spline: click its points (vertices, work points, faces or points of the sketch), then Create Spline",
        "3D Spline: щракнете точките ѝ (върхове, работни точки, стени или точки от скицата), после Create Spline",
    ),
    (
        "Dimension: click a line (its length) or two points (their distance), then type the value in the box",
        "Dimension: щракнете линия (дължината ѝ) или две точки (разстоянието), после въведете стойността в полето",
    ),
    (
        "Angle: click two lines, then type the value in the box",
        "Angle: щракнете две линии, после въведете стойността в полето",
    ),
    (
        "Helical Curve: click a point on the axis, then the start point (pitch, turns and axis are in the panel)",
        "Helical Curve: щракнете точка от оста, после началната точка (стъпка, навивки и ос са в панела)",
    ),
    (
        "Include Geometry: click a model edge to copy it into the 3D sketch",
        "Include Geometry: щракнете ръб на модела, за да го копирате в 3D скицата",
    ),
    (
        "Fix: click a point of the 3D sketch to fix or free it",
        "Fix: щракнете точка от 3D скицата, за да я фиксирате или освободите",
    ),
    (
        "Equal: click two lines of the 3D sketch",
        "Equal: щракнете две линии от 3D скицата",
    ),
    (
        "Parallel to Axis: click a line (the axis is in the panel)",
        "Parallel to Axis: щракнете линия (оста е в панела)",
    ),
    (
        "3D Sketch: pick a tool on the 3D Sketch tab, select points or lines (3D Move: M), or Finish 3D Sketch (Esc)",
        "3D Sketch: изберете инструмент от раздела 3D Sketch, изберете точки или линии (3D Move: M) или Finish 3D Sketch (Esc)",
    ),
    (
        "Sketch Driven Pattern: click the sketch whose centre points place the copies (or its browser row)",
        "Sketch Driven Pattern: щракнете скицата, чиито централни точки задават копията (или реда ѝ в дървото)",
    ),
    (
        "Sketch Driven Pattern: click a vertex or work point as the Base Point (optional), then OK",
        "Sketch Driven Pattern: щракнете връх или работна точка за Base Point (по избор), после OK",
    ),
    (
        "Revolve: click a sketch line, a work axis or a straight edge (or an origin axis in the panel) for the axis",
        "Revolve: щракнете линия от скицата, работна ос или прав ръб (или основна ос в панела) за ос",
    ),
    (
        "Circular Pattern: click a straight edge or choose an axis, set count and angle, then OK",
        "Circular Pattern: щракнете прав ръб или изберете ос, задайте брой и ъгъл, после OK",
    ),
    (
        "Mirror: click the mirror plane (an origin or work plane, or a planar face), then OK",
        "Mirror: щракнете огледалната равнина (основна или работна равнина, или плоска стена), после OK",
    ),
    (
        "Adjust: select faces, features or bodies (the Select list sets which), pick a look or a colour, then Apply",
        "Adjust: изберете стени, операции или тела (списъкът Select определя кои), изберете вид или цвят, после Apply",
    ),
    (
        "Hole: click a planar face (its normal) or a straight edge for the direction",
        "Hole: щракнете плоска стена (нормалата ѝ) или прав ръб за посоката",
    ),
    (
        "Hole: click the face where the hole ends (planar or curved)",
        "Hole: щракнете стената, в която свършва отворът (плоска или крива)",
    ),
    (
        "Hole: change the options, then OK (the centres are edited in the hole's sketch)",
        "Hole: променете настройките, после OK (центровете се редактират в скицата на отвора)",
    ),
    (
        "Hole: click a planar face, a sketch point or a circular edge for the centre",
        "Hole: щракнете плоска стена, точка от скица или кръгъл ръб за центъра",
    ),
    (
        "Hole: click more centres (a click on one removes it), straight edges to dimension the last one, then OK",
        "Hole: щракнете още центрове (клик върху център го маха), прави ръбове за размер до последния, после OK",
    ),
    (
        "Thread: click a cylindrical face near the end the thread starts at",
        "Thread: щракнете цилиндрична стена близо до края, от който започва резбата",
    ),
    (
        "Thread: set the size and the length, then OK (another face of the same diameter adds it)",
        "Thread: задайте размера и дължината, после OK (друга стена със същия диаметър се добавя)",
    ),
    (
        "Select the pull direction (a planar face, a plane, a straight edge or an axis)",
        "Изберете посоката на изваждане (плоска стена, равнина, прав ръб или ос)",
    ),
    (
        "Select the fixed plane (a planar face or a work or origin plane)",
        "Изберете неподвижната равнина (плоска стена, работна или основна равнина)",
    ),
    (
        "Select the parting tool (a plane, a planar face or a sketch)",
        "Изберете разделящия инструмент (равнина, плоска стена или скица)",
    ),
    (
        "click the profile (a closed region of a sketch)",
        "щракнете профила (затворена област на скица)",
    ),
    (
        "click the axis (a line of the sketch or a straight edge), or choose an origin or work axis",
        "щракнете оста (линия от скицата или прав ръб) или изберете основна или работна ос",
    ),
    (
        "click the profile curves (a second click removes one)",
        "щракнете кривите на профила (втори клик маха кривата)",
    ),
    (
        "click sketch points on the profile for bosses (optional), or OK",
        "щракнете точки от скицата върху профила за бобини (по избор) или OK",
    ),
    (
        "Sweep: click the profile (a closed region of a sketch)",
        "Sweep: щракнете профила (затворена област на скица)",
    ),
    (
        "Sweep: click more profiles (a second click removes one), then pick the Path",
        "Sweep: щракнете още профили (втори клик маха профила), после изберете Path",
    ),
    (
        "Sweep: click the path (a sketch curve on another plane, or model edges)",
        "Sweep: щракнете пътя (крива от скица в друга равнина или ръбове на модела)",
    ),
    (
        "Sweep: click the guide rail curve, then OK",
        "Sweep: щракнете водещата крива (Guide Rail), после OK",
    ),
    (
        "Select the sections in order (closed regions, planar faces, or a sketch point at an end; a second click drops one)",
        "Изберете сеченията по ред (затворени области, равнинни стени или точка от скица в края; втори клик маха сечението)",
    ),
    (
        "Select rails (sketch curves or edges that touch every section), or OK",
        "Изберете релси (криви от скица или ръбове, които докосват всяко сечение) или OK",
    ),
    (
        "Select the centre line (a sketch curve or edges)",
        "Изберете централната линия (крива от скица или ръбове)",
    ),
    (
        "Click a point on each section's outline, in section order",
        "Щракнете по една точка от контура на всяко сечение, по реда на сеченията",
    ),
    (
        "Select faces to draft (click near the edge that stays fixed)",
        "Изберете стените за накланяне (щракнете близо до ръба, който остава неподвижен)",
    ),
    ("Select faces to draft", "Изберете стените за накланяне"),
    (
        "Select the static edges, or Select Boundary",
        "Изберете неподвижните ръбове или Select Boundary",
    ),
    (
        "Select faces to remove (none: a closed cavity)",
        "Изберете стените за махане (без стени: затворена кухина)",
    ),
    (", or OK (Enter)", " или OK (Enter)"),
    (
        "Select the faces to delete",
        "Изберете стените за изтриване",
    ),
    (
        "Select the bodies to move",
        "Изберете телата за преместване",
    ),
    (
        "Select the edge or axis to move along (or X, Y, Z)",
        "Изберете ръба или оста, по която да се премести (или X, Y, Z)",
    ),
    (
        "Select the edge or axis to turn about (or X, Y, Z)",
        "Изберете ръба или оста, около която да се завърти (или X, Y, Z)",
    ),
    (
        "Select a face of each lump or void to delete (Select Other reaches a void)",
        "Изберете стена на всяко парче или кухина за изтриване (кухината се достига със Select Other)",
    ),
    (
        "Select the faces to thicken or offset",
        "Изберете стените за удебеляване или отместване",
    ),
    (
        "Select the surface bodies to thicken",
        "Изберете повърхнинните тела за удебеляване",
    ),
    ("Select the base body", "Изберете основното тяло"),
    (
        "Select the toolbodies (a second click drops one)",
        "Изберете телата-инструменти (втори клик маха тяло)",
    ),
    (
        "Select the split tool (a work or origin plane, a sketch or a surface body)",
        "Изберете инструмента за рязане (работна или основна равнина, скица или повърхнина)",
    ),
    ("Select the faces to split", "Изберете стените за разделяне"),
    ("Select the solid", "Изберете тялото"),
    (
        "Ready — Start 2D Sketch (S), or right-click a face: New Sketch",
        "Готово — Start 2D Sketch (S), или десен клик върху стена: New Sketch",
    ),
    (
        "Home: New or Open a file, or double-click a recent one",
        "Home: New или Open на файл, или двоен клик върху скорошен",
    ),
    (
        "Select a planar face or an origin plane to sketch on (Esc cancels)",
        "Изберете плоска стена или равнина на Origin за скицата (Esc отказва)",
    ),
    (
        "Select geometry, drag points; Delete removes the selection",
        "Изберете геометрия, влачете точки; Delete изтрива избраното",
    ),
    (
        "Line: click the start point (drag from a curve end for a tangent/perpendicular arc)",
        "Line: щракнете началната точка (влачене от край на крива дава допирателна/перпендикулярна дъга)",
    ),
    (
        "Line: click the next point (Esc or right-click ends; Ctrl = no inference)",
        "Line: щракнете следващата точка (Esc или десен клик завършва; Ctrl = без разпознаване)",
    ),
    (
        "Center Point Circle: click the centre",
        "Center Point Circle: щракнете центъра",
    ),
    (
        "Center Point Circle: click a point on the circle (on a curve = tangent)",
        "Center Point Circle: щракнете точка от окръжността (върху крива = допирателна)",
    ),
    (
        "Tangent Circle: select three lines",
        "Tangent Circle: изберете три линии",
    ),
    (
        "Three Point Arc: click the two end points",
        "Three Point Arc: щракнете двата края",
    ),
    (
        "Three Point Arc: click a point on the arc (sets side and radius)",
        "Three Point Arc: щракнете точка от дъгата (страна и радиус)",
    ),
    (
        "Tangent Arc: click the end of a line or arc",
        "Tangent Arc: щракнете края на линия или дъга",
    ),
    (
        "Tangent Arc: click the arc end point",
        "Tangent Arc: щракнете края на дъгата",
    ),
    (
        "Center Point Arc: click the centre",
        "Center Point Arc: щракнете центъра",
    ),
    (
        "Center Point Arc: click the start point (radius)",
        "Center Point Arc: щракнете началната точка (радиус)",
    ),
    (
        "Center Point Arc: click the end point",
        "Center Point Arc: щракнете крайната точка",
    ),
    (
        "Two Point Rectangle: click two opposite corners",
        "Two Point Rectangle: щракнете два срещуположни ъгъла",
    ),
    (
        "Three Point Rectangle: click a corner, then the end of the first side",
        "Three Point Rectangle: щракнете ъгъл, после края на първата страна",
    ),
    (
        "Three Point Rectangle: click to set the adjacent side",
        "Three Point Rectangle: щракнете за съседната страна",
    ),
    (
        "Center Rectangle: click the centre, then a corner",
        "Center Rectangle: щракнете центъра, после ъгъл",
    ),
    (
        "Center Rectangle: click the centre, then half a side",
        "Center Rectangle: щракнете центъра, после половин страна",
    ),
    (
        "Center Rectangle: click to set the adjacent side",
        "Center Rectangle: щракнете за съседната страна",
    ),
    (
        "Center to Center Slot: click both arc centres",
        "Center to Center Slot: щракнете двата центъра на дъгите",
    ),
    (
        "Overall Slot: click both slot ends",
        "Overall Slot: щракнете двата края на слота",
    ),
    (
        "Center Point Slot: click the slot centre, then an arc centre",
        "Center Point Slot: щракнете центъра на слота, после център на дъга",
    ),
    (
        "Three Point Arc Slot: click start, end, then a point on the arc",
        "Three Point Arc Slot: щракнете начало, край, после точка от дъгата",
    ),
    (
        "Center Point Arc Slot: click the centre, start, then end",
        "Center Point Arc Slot: щракнете център, начало, после край",
    ),
    ("Slot: click to set the width", "Slot: щракнете за ширината"),
    (
        "Polygon: click the centre, then a vertex (inscribed) or side midpoint (circumscribed)",
        "Polygon: щракнете центъра, после връх (вписан) или среда на страна (описан)",
    ),
    (
        "Spline: click control points; Enter or double-click finishes",
        "Spline: щракнете контролните точки; Enter или двоен клик завършва",
    ),
    (
        "Interpolation Spline: click the points it passes through; Enter or double-click finishes, the first point closes it",
        "Interpolation Spline: щракнете точките, през които минава; Enter или двоен клик завършва, първата точка го затваря",
    ),
    ("Point: click to place", "Point: щракнете, за да поставите"),
    (
        "Dimension: select a line, circle, arc or point",
        "Dimension: изберете линия, окръжност, дъга или точка",
    ),
    (
        "Dimension: select more geometry, or click empty space to place",
        "Dimension: изберете още геометрия или щракнете на празно място, за да поставите",
    ),
    (
        "Trim: click the part of a curve to remove (Shift = Extend)",
        "Trim: щракнете частта от кривата за премахване (Shift = Extend)",
    ),
    (
        "Extend: click near the end to extend (Shift = Trim)",
        "Extend: щракнете близо до края за удължаване (Shift = Trim)",
    ),
    (
        "Split: click a curve near where it should be split",
        "Split: щракнете кривата там, където да се раздели",
    ),
    (
        "Offset: select a curve (Loop Select / Constrain Offset in Properties)",
        "Offset: изберете крива (Loop Select / Constrain Offset в Properties)",
    ),
    (
        "Offset: click to set the offset distance",
        "Offset: щракнете за отстоянието",
    ),
    (
        "Select the first line, or click a corner (size in Properties)",
        "Изберете първата линия или щракнете ъгъл (размерът е в Properties)",
    ),
    ("Select the second line", "Изберете втората линия"),
    ("Select the first line", "Изберете първата линия"),
    (
        "Select geometry, then press Enter (or right-click: Next)",
        "Изберете геометрия, после Enter (или десен клик: Next)",
    ),
    (
        "Scale: click the base point (scale factor in Properties)",
        "Scale: щракнете базовата точка (мащабът е в Properties)",
    ),
    (
        "Stretch: click the base point",
        "Stretch: щракнете базовата точка",
    ),
    (
        "Stretch: click the destination point",
        "Stretch: щракнете целевата точка",
    ),
    ("Click the base point", "Щракнете базовата точка"),
    ("Click the destination point", "Щракнете целевата точка"),
    ("Rotate: click the centre point", "Rotate: щракнете центъра"),
    (
        "Rotate: click a reference point",
        "Rotate: щракнете опорна точка",
    ),
    (
        "Rotate: click to set the angle",
        "Rotate: щракнете за ъгъла",
    ),
    (
        "Mirror: click the mirror line",
        "Mirror: щракнете линията на огледалото",
    ),
    (
        "Pattern at Points: click the base point of the selected geometry",
        "Pattern at Points: щракнете базовата точка на избраната геометрия",
    ),
    (
        "Pattern at Points: click target points (empty space adds a point); Enter: finish",
        "Pattern at Points: щракнете целевите точки (празно място добавя точка); Enter: край",
    ),
    ("Coincident: select a point", "Coincident: изберете точка"),
    (
        "Coincident: select a point or curve to constrain it to",
        "Coincident: изберете точка или крива, към която да се свърже",
    ),
    (
        "Concentric: select the first circle or arc",
        "Concentric: изберете първата окръжност или дъга",
    ),
    (
        "Concentric: select the second circle or arc",
        "Concentric: изберете втората окръжност или дъга",
    ),
    (
        "Mirror: press Apply or Enter, or click another line",
        "Mirror: натиснете Apply или Enter, или щракнете друга линия",
    ),
    (
        "Fix: select a point or curve",
        "Fix: изберете точка или крива",
    ),
    (
        "Select a line, or a first point (Shift + click: the other direction)",
        "Изберете линия или първа точка (Shift + клик: другата посока)",
    ),
    (
        "Select the second point (Shift + click: the other direction)",
        "Изберете втората точка (Shift + клик: другата посока)",
    ),
    ("Select the second point", "Изберете втората точка"),
    (
        "Tangent: select the first curve",
        "Tangent: изберете първата крива",
    ),
    (
        "Tangent: select the second curve",
        "Tangent: изберете втората крива",
    ),
    (
        "Symmetric: select the first point or curve",
        "Symmetric: изберете първата точка или крива",
    ),
    (
        "Symmetric: select the second point or curve",
        "Symmetric: изберете втората точка или крива",
    ),
    (
        "Symmetric: select the symmetry line",
        "Symmetric: изберете оста на симетрия",
    ),
    (
        "Equal: select a line, circle or arc",
        "Equal: изберете линия, окръжност или дъга",
    ),
    (
        "Equal: select another of the same kind",
        "Equal: изберете друга от същия вид",
    ),
    (
        "Select the geometry to pattern (click curves; Enter: next)",
        "Изберете геометрията за масива (щракнете криви; Enter: напред)",
    ),
    (
        "Direction 1: click a line (or X / Y in the dialog)",
        "Direction 1: щракнете линия (или X / Y в диалога)",
    ),
    (
        "Direction 2 (optional): click a line, or OK",
        "Direction 2 (по избор): щракнете линия или OK",
    ),
    (
        "Centre: click a point (or 'By radius' in the dialog)",
        "Център: щракнете точка (или 'By radius' в диалога)",
    ),
    (
        "Path: click a line, arc or spline",
        "Path: щракнете линия, дъга или сплайн",
    ),
    (
        "Base point: click a point of the geometry",
        "Базова точка: щракнете точка от геометрията",
    ),
    (
        "Targets: click points (empty space adds one); OK when done",
        "Цели: щракнете точки (празно място добавя); OK накрая",
    ),
    (
        "Shift+Middle / F4: orbit · Middle / F2: pan · Wheel / F3: zoom · F6: home",
        "Shift+среден / F4: завъртане · среден / F2: местене · колелце / F3: мащаб · F6: начало",
    ),
    (
        "Left: orbit · Right/Middle: pan · Wheel: zoom · Double-click: fit",
        "Ляв: завъртане · десен/среден: местене · колелце: мащаб · двоен клик: всичко",
    ),
    // ---- spring generators (design::explain_springs)
    (
        "Follows from the other values (shown greyed)",
        "Следва от другите стойности (показва се в сиво)",
    ),
    (
        "The hand the wire is wound in, seen along the axis.",
        "Посоката на навиване на тела, гледано по оста.",
    ),
    (
        "The wire's diameter; the rate grows with d⁴ and the stress falls with d³.",
        "Диаметърът на тела; коравината расте с d⁴, напрежението пада с d³.",
    ),
    (
        "Which diameter is typed; the other two follow from it and the wire (D = Do − d = Di + d) and are shown greyed.",
        "Кой диаметър се въвежда; другите два следват от него и тела (D = Do − d = Di + d) и се показват в сиво.",
    ),
    (
        "The coils' outside diameter.",
        "Външният диаметър на навивките.",
    ),
    (
        "The diameter of the wire's centre line; the formulas use it.",
        "Диаметърът на средната линия на тела; формулите използват него.",
    ),
    (
        "The coils' inside diameter; a pin or rod inside needs clearance.",
        "Вътрешният диаметър на навивките; щифт или прът вътре изисква хлабина.",
    ),
    (
        "The coils that spring; the rate falls in proportion to them.",
        "Работните навивки; коравината намалява пропорционално на тях.",
    ),
    (
        "The distance from one coil to the next along the axis.",
        "Разстоянието от една навивка до следващата по оста.",
    ),
    (
        "The wire's density, for the spring's mass.",
        "Плътността на тела, за масата на пружината.",
    ),
    (
        "Which length the model is built at; free, at the minimum or working load, at the load of the allowed stress, or a typed length.",
        "При каква дължина се строи моделът: свободна, при минимален или работен товар, при товара на допустимото напрежение или въведена дължина.",
    ),
    (
        "The shape of the start hook (a loop of the wire standing in a plane through the axis).",
        "Формата на началната кука (примка от тела в равнина през оста).",
    ),
    (
        "From the body's end to the inside of the start hook, where the pin bears.",
        "От края на тялото до вътрешната страна на началната кука, където опира щифтът.",
    ),
    (
        "Which of free length, active coils and hook lengths follows from the other two (greyed and shown).",
        "Коя от свободната дължина, работните навивки и дължините на куките следва от другите две (в сиво).",
    ),
    (
        "The free length from the inside of one hook to the inside of the other, L0 = Lk + Lh1 + Lh2.",
        "Свободната дължина от вътрешната страна на едната кука до другата, L0 = Lk + Lh1 + Lh2.",
    ),
    (
        "The load the coils are wound with; the spring does not extend below it.",
        "Силата, с която са навити навивките; под нея пружината не се удължава.",
    ),
    (
        "The load in the installed position.",
        "Товарът в монтирано положение.",
    ),
    ("The largest load in work.", "Най-големият работен товар."),
    (
        "The coils bend under the torque (Kimball and Barr §44 after Reuleaux): ϑ = M·l / (E·I), σ = M / Z for round wire. The arms are rigid, the curvature of the wire is left out; winding up closes the coils on the pin.",
        "Навивките се огъват под момента (Kimball и Barr §44 по Reuleaux): ϑ = M·l / (E·I), σ = M / Z за кръгъл тел. Рамената са твърди, кривината на тела се пренебрегва; навиването затяга навивките около щифта.",
    ),
    (
        "Whether the torque winds the coils up (they close on the pin) or unwinds them (they open).",
        "Дали моментът навива навивките (затягат се около щифта) или ги развива (отварят се).",
    ),
    (
        "The largest torque in work (the arm's force × its lever).",
        "Най-големият работен момент (силата на рамото × рамото).",
    ),
    (
        "The wire's modulus; the rate is proportional to it.",
        "Модулът на еластичност на тела; коравината е пропорционална на него.",
    ),
    (
        "The disc's outside diameter.",
        "Външният диаметър на диска.",
    ),
    (
        "The disc's inside diameter; a picked bolt or rod proposes it.",
        "Вътрешният диаметър на диска; избран болт или прът го предлага.",
    ),
    ("The disc's thickness.", "Дебелината на диска."),
    (
        "The unloaded disc's overall height, H0 = h0 + t (h0 the cone's height).",
        "Общата височина на ненатоварения диск, H0 = h0 + t (h0 е височината на конуса).",
    ),
    (
        "Stacks several discs instead of one.",
        "Нарежда няколко диска вместо един.",
    ),
    (
        "Turns the set end for end on its start plane.",
        "Обръща пакета върху началната му равнина.",
    ),
    (
        "One disc's deflection from free; it gives the loaded heights and the Loaded State.",
        "Провисването на един диск от свободното положение; дава натоварените височини и Loaded State.",
    ),
    (
        "Geometry only; the disc or set, its stacking, heights and travel. No free source gives the load–deflection relation of a coned disc, so forces and stresses are not calculated.",
        "Само геометрия; дискът или пакетът, подреждането, височините и ходът. Никой свободен източник не дава зависимостта сила–провисване на коничен диск, затова сили и напрежения не се изчисляват.",
    ),
    // ---- belt and chain generators: the Design page (gui/belt_grid.rs)
    (
        "Choose the belt from the library (every standard with its section, filtered by category)",
        "Изберете ремъка от библиотеката (всеки стандарт със сечението си, филтриран по категория)",
    ),
    (
        "in travel order; the first drives, the last sliding one meets the length",
        "по посоката на движение; първата задвижва, последната подвижна спазва дължината",
    ),
    (
        "Flips the wrap side; the belt runs round this pulley from the other side (inside the loop or on its back)",
        "Обръща страната на обхвата; ремъкът минава около тази шайба от другата страна (вътре в контура или по гърба си)",
    ),
    (
        "Adds a pulley below the drive, in the list where the belt runs round it (move it after)",
        "Добавя шайба под предавката, в списъка там, където ремъкът минава около нея (преместете я после)",
    ),
    (
        "Adds a flat idler on the back of the longest span (a tensioner when it slides or turns)",
        "Добавя гладка ролка на гърба на най-дългия клон (обтегач, когато се плъзга или върти)",
    ),
    (
        "On the belt's back (outside the loop)",
        "По гърба на ремъка (извън контура)",
    ),
    ("Inside the loop", "Вътре в контура"),
    (
        "Back to the automatic size (the smallest good one, twice it for a driven pulley)",
        "Обратно към автоматичния размер (най-малкият подходящ, двойно повече за задвижвана шайба)",
    ),
    ("automatic", "автоматично"),
    (
        "Until a shaft is picked the pulley stands at X / Y",
        "Докато не е избран вал, шайбата стои в X / Y",
    ),
    ("Arm length", "Дължина на рамото"),
    (
        "A drive needs at least two pulleys",
        "Предавката изисква поне две шайби",
    ),
    (
        "a sold standard: its numbers come from no free source yet, so the size cannot be used (spec 6.2 §0: the owner decides)",
        "платен стандарт: числата му още не идват от свободен източник, затова размерът не може да се използва (spec 6.2 §0: решава собственикът)",
    ),
    // ---- belt and chain generators (design::explain_belts inputs)
    (
        "Grooved (V-belt), toothed (synchronous belt) or a sprocket (chain) carries the belt and turns at the ratio; Flat (idler) only guides it.",
        "Шайба с канали (клиновиден ремък), зъбна шайба (зъбен ремък) или верижно колело (верига) носи ремъка и се върти с предавателното число; Flat (ролка) само го води.",
    ),
    (
        "Grooved or toothed on every driving and driven shaft; flat idlers to tension the belt or to lead it round an obstacle.",
        "С канали или зъби на всеки задвижващ и задвижван вал; гладки ролки за опъване на ремъка или за заобикаляне на препятствие.",
    ),
    (
        "Which side of the belt runs on the pulley; inside the loop, or on the belt's back (the pulley outside the loop, turning the other way). Flip moves the pulley across its span to the other side.",
        "Коя страна на ремъка лежи на шайбата; вътре в контура или по гърба на ремъка (шайбата е извън контура и се върти обратно). Flip премества шайбата през клона на другата страна.",
    ),
    (
        "Driving and driven pulleys inside; tensioning idlers often on the back of the slack span.",
        "Задвижващата и задвижваните шайби вътре; обтегачните ролки често по гърба на хлабавия клон.",
    ),
    (
        "A V-belt's back on a grooved pulley or a single-sided synchronous belt's back on a toothed one does not work (warned).",
        "Гърбът на клиновиден ремък върху шайба с канали или на едностранен зъбен ремък върху зъбна шайба не работи (предупреждение).",
    ),
    (
        "The pulley's datum (pitch) diameter; Auto takes the smallest the section allows, twice it for a driven pulley.",
        "Изчислителният (делителен) диаметър на шайбата; Auto взема най-малкия, който сечението допуска, двойно повече за задвижвана шайба.",
    ),
    (
        "At least the section's smallest pulley; larger pulleys bend the belt less and last longer.",
        "Поне най-малката шайба за сечението; по-големите шайби огъват ремъка по-малко и той трае по-дълго.",
    ),
    (
        "Below the section's smallest pulley; the belt bends too hard (warned).",
        "Под най-малката шайба за сечението; ремъкът се огъва твърде силно (предупреждение).",
    ),
    (
        "Teeth of this pulley or sprocket; Auto takes the profile's minimum (chains: 17), twice it for a driven one. The ratio to the driver is the teeth's ratio.",
        "Зъбите на тази шайба или верижно колело; Auto взема минимума на профила (вериги: 17), двойно повече за задвижвано. Предавателното число спрямо задвижващото е отношението на зъбите.",
    ),
    (
        "Synchronous, at least the profile's minimum; chains, 17–25 for smooth running.",
        "Зъбни ремъци, поне минимума на профила; вериги, 17–25 за плавен ход.",
    ),
    (
        "Few teeth; rough running and wear (warned).",
        "Малко зъби; неравен ход и износване (предупреждение).",
    ),
    (
        "A flat idler's outside diameter; Auto takes the first pulley's size.",
        "Външният диаметър на гладка ролка; Auto взема размера на първата шайба.",
    ),
    (
        "The pulley's bore (0: none). A picked shaft proposes its diameter.",
        "Отворът на шайбата (0: без). Избран вал предлага диаметъра си.",
    ),
    (
        "How the pulley is held; Fixed by Coordinates (X and Y typed), Fixed by Geometry (on a picked shaft), Free Sliding (along the line from the pulley before it), Controlled Sliding (along a typed direction) or Rotation Driven (on an arm turning about a centre: a tensioner). The last moving pulley meets the belt's length.",
        "Как е закрепена шайбата; Fixed by Coordinates (въведени X и Y), Fixed by Geometry (на избран вал), Free Sliding (по линията от предишната шайба), Controlled Sliding (по въведена посока) или Rotation Driven (на рамо, въртящо се около център: обтегач). Последната подвижна шайба спазва дължината на ремъка.",
    ),
    (
        "Driving and driven pulleys fixed; one pulley or idler sliding or on an arm, so the belt can take a standard length.",
        "Задвижващата и задвижваните шайби неподвижни; една шайба или ролка плъзгаща се или на рамо, за да може ремъкът да има стандартна дължина.",
    ),
    (
        "Nothing moves; the belt takes the length the pulleys give, a length no belt has (warned).",
        "Нищо не се движи; ремъкът взема дължината, която шайбите дават, дължина, каквато ремък няма (предупреждение).",
    ),
    (
        "More than one moving pulley; only the last one moves (warned).",
        "Повече от една подвижна шайба; движи се само последната (предупреждение).",
    ),
    (
        "The pulley centre's X in the drive's plane (pulley 1 at the origin when it stands on no shaft).",
        "X на центъра на шайбата в равнината на предавката (шайба 1 в началото, когато не стои на вал).",
    ),
    (
        "The pulley centre's Y in the drive's plane.",
        "Y на центъра на шайбата в равнината на предавката.",
    ),
    (
        "Where the moving pulley starts (X); it then moves until the belt has its length.",
        "Откъде тръгва подвижната шайба (X); после тя се движи, докато ремъкът получи дължината си.",
    ),
    (
        "Near where it should end; the nearest place that gives the length is taken.",
        "Близо до мястото, където трябва да спре; взема се най-близкото място, което дава дължината.",
    ),
    (
        "Where the moving pulley starts (Y).",
        "Откъде тръгва подвижната шайба (Y).",
    ),
    (
        "The direction a Controlled Sliding pulley moves in, as an angle from the drive's X axis.",
        "Посоката, в която се движи шайба с Controlled Sliding, като ъгъл от оста X на предавката.",
    ),
    (
        "Square to the span it presses; the shortest travel for a change of length.",
        "Перпендикулярно на клона, който натиска; най-краткият ход за промяна на дължината.",
    ),
    (
        "Along the span; the length hardly changes and no place may give it.",
        "По клона; дължината почти не се променя и може да няма място, което да я дава.",
    ),
    (
        "The centre a tensioner's arm turns about (X); the arm's length is the distance to the pulley.",
        "Центърът, около който се върти рамото на обтегача (X); дължината на рамото е разстоянието до шайбата.",
    ),
    (
        "Close to the pulley, away from the span it presses.",
        "Близо до шайбата, далеч от клона, който натиска.",
    ),
    (
        "The centre a tensioner's arm turns about (Y).",
        "Центърът, около който се върти рамото на обтегача (Y).",
    ),
    (
        "Moves the belt's plane off the picked plane, along its normal.",
        "Отмества равнината на ремъка от избраната равнина по нейната нормала.",
    ),
    (
        "The driving pulley's bore (0: none). A picked cylinder gives it.",
        "Отворът на задвижващата шайба (0: без). Избран цилиндър го задава.",
    ),
    (
        "The second pulley's bore (0: none).",
        "Отворът на втората шайба (0: без).",
    ),
    (
        "The distance between the two pulleys' axes before the belt's length is met; pulley 2 then slides along the line of centres to the standard length. Two picked axes give it.",
        "Разстоянието между осите на двете шайби преди да се спази дължината на ремъка; после шайба 2 се плъзга по линията на центровете до стандартната дължина. Две избрани оси го задават.",
    ),
    (
        "Adds a flat idler pressing on a span; it increases the wrap or takes up slack.",
        "Добавя гладка обтегачна ролка, която натиска клон на ремъка; тя увеличава обхвата или поема хлабината.",
    ),
    (
        "When on, the idler presses the upper span from outside (on the belt's back); when off, it runs inside the loop on the lower span.",
        "Включено: ролката натиска горния клон отвън (по гърба на ремъка); изключено: тя е вътре в контура, на долния клон.",
    ),
    (
        "The idler's outside diameter.",
        "Външният диаметър на ролката.",
    ),
    (
        "Where along the line of centres, from pulley 1, the idler presses.",
        "Къде по линията на центровете, от шайба 1, натиска ролката.",
    ),
    (
        "How far the idler pushes the span past its straight line.",
        "Колко ролката избутва клона от правата му линия.",
    ),
    (
        "When on, the belt keeps its length: the sliding pulley or tensioner moves to keep it as the other pulleys move, in this window and in the assembly when a shaft moves; only a typed length changes it (Inventor). When off, the nearest standard length is taken as the pulleys change, and a tensioner turned by hand in the assembly gives the belt the length it now needs.",
        "Включено: ремъкът пази дължината си: плъзгащата се шайба или обтегачът се местят, за да я запазят, когато другите шайби се преместят, в този прозорец и в сглобката при преместен вал; само въведена дължина я променя (Inventor). Изключено: взема се най-близката стандартна дължина при промяна на шайбите, а обтегач, завъртян на ръка в сглобката, дава на ремъка дължината, която вече му трябва.",
    ),
    (
        "Off while designing; on once the belt is bought.",
        "Изключено, докато проектирате; включено, щом ремъкът е купен.",
    ),
    (
        "Drag the row to change the travel order",
        "Плъзнете реда, за да смените реда на обхождане",
    ),
    ("Seats", "Опори"),
    (
        "The coordinate systems the drive's pulleys and tensioner arms stand on",
        "Координатните системи, на които стоят шайбите и рамената на обтегачите на предавката",
    ),
    (
        "The coordinate systems the generated components stand on",
        "Координатните системи, на които стоят генерираните компоненти",
    ),
    ("Gear 1", "Колело 1"),
    ("Gear 2", "Колело 2"),
    ("Model", "Модел"),
    ("Gear Type", "Вид колело"),
    ("Component", "Компонент"),
    ("Existing", "Съществуващ"),
    ("Virtual", "Виртуален"),
    (
        "Only a pulley the drive makes gets a bore",
        "Отвор получава само шайба, която предавката създава",
    ),
    (
        "An existing pulley stands where it is, on its own axis",
        "Съществуващата шайба остава където е, на собствената си ос",
    ),
    (
        "Pick the existing pulley's cylindrical face or circular edge",
        "Изберете цилиндричната повърхнина или кръговия ръб на съществуващата шайба",
    ),
    (
        "What stands for the pulley in the assembly; Component makes a new part, Existing takes a part already there (pick its cylindrical face or circular edge: it stays where it is and is linked and checked), Virtual is calculation only (no part, no BOM row; the belt still runs round it).",
        "Какво представя шайбата в сглобката; Component създава нов детайл, Existing взема детайл, който вече е там (изберете цилиндричната му повърхнина или кръгов ръб: остава където е, свързва се и се проверява), Virtual е само изчисление (без детайл и ред в спецификацията; ремъкът пак минава около нея).",
    ),
    (
        "Component; Existing for a pulley or sprocket already modelled on its shaft; Virtual for a pulley outside the model (a motor's own pulley).",
        "Component; Existing за шайба или верижно колело, вече моделирани на вала си; Virtual за шайба извън модела (собствената шайба на двигател).",
    ),
    (
        "An existing pulley stands where it is; it cannot slide or turn on an arm.",
        "Съществуващата шайба остава където е; не може да се плъзга или да се върти на рамо.",
    ),
    ("Arm Center", "Център на рамото"),
    ("Slide Along", "Плъзгане по"),
    (
        "Solid makes a band round the pulleys (no teeth), Sketch only the pitch line.",
        "Solid прави лента около шайбите (без зъби), Sketch само делителната линия.",
    ),
    (
        "Solid makes a band of the plates' height round the sprockets, Sketch only the pitch line.",
        "Solid прави лента с височината на плочките около зъбните колела, Sketch само делителната линия.",
    ),
    (
        "Which two of power, speed and torque are given; the third follows (T = P / ω).",
        "Кои две от мощност, обороти и въртящ момент са дадени; третото следва (T = P / ω).",
    ),
    (
        "The power at the driving pulley (pulley 1).",
        "Мощността на задвижващата шайба (шайба 1).",
    ),
    (
        "The driving pulley's speed.",
        "Оборотите на задвижващата шайба.",
    ),
    (
        "The torque at the driving pulley.",
        "Въртящият момент на задвижващата шайба.",
    ),
    (
        "Multiplies the power for shocks and daily hours; the drive is sized for P·Ks.",
        "Умножава мощността за удари и часове работа на ден; предавката се оразмерява за P·Ks.",
    ),
    (
        "When on, the allowed tension and the mass below are typed (the belt maker's values); when off, the typical values of the section are used.",
        "Включено: допустимото опъване и масата по-долу се въвеждат (стойностите на производителя); изключено: типичните стойности на сечението.",
    ),
    (
        "Teeth of the driving pulley or sprocket.",
        "Зъбите на задвижващата шайба или верижно колело.",
    ),
    (
        "Teeth of the second pulley or sprocket; z2 / z1 is the ratio.",
        "Зъбите на втората шайба или верижно колело; z2 / z1 е предавателното отношение.",
    ),
    (
        "The V-belt section (ISO 4184): narrow SPZ … SPC or classical Z … E. It sets the groove, the smallest pulley and the belt's strength.",
        "Сечението на клиновидния ремък (ISO 4184): тесни SPZ … SPC или класически Z … E. То задава канала, най-малката шайба и якостта на ремъка.",
    ),
    (
        "Belts side by side in grooves of the same pulleys.",
        "Ремъци един до друг в каналите на едни и същи шайби.",
    ),
    (
        "The belt's length on the datum line (0: the standard length nearest to the drawn drive). Pulley 2 slides to meet it.",
        "Дължината на ремъка по изчислителната линия (0: стандартната дължина, най-близка до начертаната предавка). Шайба 2 се плъзга, за да я спази.",
    ),
    (
        "The driving pulley's datum diameter, where the belt's datum width lies (0: a default above the section's smallest).",
        "Изчислителният диаметър на задвижващата шайба, където лежи изчислителната ширина на ремъка (0: подразбиране над най-малкия за сечението).",
    ),
    (
        "The driven pulley's datum diameter; dd2 / dd1 is the ratio (slip of 1–2 % left out).",
        "Изчислителният диаметър на задвижваната шайба; dd2 / dd1 е предавателното отношение (хлъзгането от 1–2 % не се отчита).",
    ),
    (
        "Strength Check checks the given belts against the load; Design Number of Belts finds how many belts the load needs.",
        "Strength Check проверява дадените ремъци спрямо товара; Design Number of Belts намира колко ремъка са нужни.",
    ),
    (
        "Friction between belt and pulley on a flat face; the groove raises it to μ / sin(θg/2).",
        "Триенето между ремък и шайба при плоска повърхнина; каналът го повишава до μ / sin(θg/2).",
    ),
    (
        "The tight side's tension one belt may carry (the maker's rating): the pull is limited by it less the centrifugal tension.",
        "Опъването на опънатия клон, което един ремък може да носи (по данни на производителя); тягата е ограничена от него минус центробежното опъване.",
    ),
    (
        "One belt's mass per metre: its centrifugal tension q·v² takes part of the allowed tension.",
        "Масата на един метър ремък; центробежното му опъване q·v² отнема част от допустимото опъване.",
    ),
    (
        "The tooth profile; HTD round teeth 3M … 14M or the inch series MXL … XH. It sets the pitch, the teeth and the belt's strength.",
        "Профилът на зъбите; HTD кръгли зъби 3M … 14M или инчовата серия MXL … XH. Той задава стъпката, зъбите и якостта на ремъка.",
    ),
    (
        "The belt's width (a standard width of the profile); the pulleys are 2 mm wider.",
        "Ширината на ремъка (стандартна за профила); шайбите са с 2 mm по-широки.",
    ),
    (
        "The belt's number of teeth (0: the nearest to the drawn drive); its length is zb × pitch.",
        "Броят зъби на ремъка (0: най-близкият до начертаната предавка); дължината му е zb × стъпката.",
    ),
    (
        "Strength Check checks the given width against the load; Design Belt Width finds the narrowest width that carries it.",
        "Strength Check проверява дадената ширина спрямо товара; Design Belt Width намира най-тясната ширина, която го носи.",
    ),
    (
        "The installation tension; the slack side keeps (f − 1) × the effective pull, so the teeth do not jump.",
        "Монтажното опъване; ненатоварният клон пази (f − 1) × полезната тяга, за да не прескачат зъбите.",
    ),
    (
        "The pull one mm of the belt's width carries with six or more teeth in mesh (the maker's rating at the speed).",
        "Тягата, която един mm ширина на ремъка носи при шест или повече зъба в зацепване (по данни на производителя при тези обороти).",
    ),
    (
        "The belt's mass per metre and mm of width, for its centrifugal tension.",
        "Масата на ремъка на метър и на mm ширина, за центробежното му опъване.",
    ),
    (
        "The roller chain (ISO 606): B series (European) or A series (ANSI 40 … 120). It sets the pitch, roller, strength and mass.",
        "Ролковата верига (ISO 606): серия B (европейска) или серия A (ANSI 40 … 120). Тя задава стъпката, ролката, якостта и масата.",
    ),
    (
        "Simplex, duplex or triplex: the strands share the load.",
        "Едноредова, двуредова или триредова; редовете си поделят товара.",
    ),
    (
        "How the number of links is rounded (Even Only needs no offset link; Odd or Even; Custom is typed).",
        "Как се закръгля броят звена (Even Only не иска преходно звено; Odd or Even; Custom се въвежда).",
    ),
    (
        "The chain's links when Chain Links is Custom; the second sprocket slides to fit them.",
        "Звената на веригата при Chain Links = Custom; второто колело се плъзга, за да ги побере.",
    ),
    (
        "The power the chain delivers over what it takes.",
        "Мощността, която веригата предава, спрямо тази, която получава.",
    ),
    (
        "The life the drive should reach (Inventor rates wear with it; no free source gives that rating, so it is not used yet).",
        "Животът, който предавката трябва да достигне (Inventor оценява износването с него; свободен източник за тази оценка няма, затова още не се използва).",
    ),
    (
        "The stretch by wear the drive allows, as a fraction (not used yet).",
        "Удължението от износване, което предавката допуска, като дял (още не се използва).",
    ),
    (
        "Clean or soiled (abrasive dust) surroundings (not used yet).",
        "Чиста или замърсена (абразивен прах) среда (още не се използва).",
    ),
    (
        "How the chain is oiled (not used yet).",
        "Как се смазва веригата (още не се използва).",
    ),
    (
        "When on, the tensile strength and mass below are typed (the maker's); when off, the ISO 606 values are used.",
        "Включено: якостта на опън и масата по-долу се въвеждат (на производителя); изключено: стойностите по ISO 606.",
    ),
    (
        "One strand's minimum breaking load.",
        "Минималната разрушаваща сила на един ред.",
    ),
    (
        "One strand's mass per metre, for the centrifugal force q·v².",
        "Масата на метър на един ред, за центробежната сила q·v².",
    ),
    (
        "The least breaking load over the greatest span tension accepted.",
        "Най-малкото приемливо отношение на разрушаващата сила към най-голямото опъване в клона.",
    ),
    (
        "When on, the pins' bearing pressure is checked against the permissible value; when off, it is only shown.",
        "Включено: натискът в шарнирите се проверява спрямо допустимия; изключено: само се показва.",
    ),
    (
        "The pressure the pins may bear on their projected area (pin diameter × bush length).",
        "Натискът, който шарнирите могат да понесат върху проекционната си площ (диаметър на болта × дължина на втулката).",
    ),
    // ---- spring generators' results (spring_window, shown through lines_body)
    ("Allowed Bending Stress", "Допустимо напрежение на огъване"),
    ("Allowed Stress", "Допустимо напрежение"),
    ("Body Length", "Дължина на тялото"),
    ("Check", "Проверка"),
    ("Normal Stress", "Нормално напрежение"),
    ("Shear Stress", "Тангенциално напрежение"),
    ("Reduced Stress", "Еквивалентно напрежение"),
    ("Comparative Stress", "Сравнително напрежение"),
    ("Allowable Stress", "Допустимо напрежение"),
    ("Positive", "Положителна"),
    ("Negative", "Отрицателна"),
    ("Static Safety", "Статичен коефициент на сигурност"),
    ("Weld Length", "Дължина на шева"),
    ("Weld Area", "Площ на шева"),
    ("Section Modulus", "Съпротивителен момент"),
    ("Weld Leg", "Катет на шева"),
    ("Centroid", "Център на тежестта"),
    ("Polar Moment of the Weld", "Полярен момент на шева"),
    ("Most Loaded Point", "Най-натоварена точка"),
    ("Smallest Weld Throat", "Най-малка дебелина на шева"),
    ("Pressure on the Plate", "Налягане върху листа"),
    ("Fewest Welds", "Най-малък брой шевове"),
    ("Pressure on the Sheet", "Налягане върху ламарината"),
    ("Fewest Spots", "Най-малък брой точки"),
    ("Usual Spot Diameter", "Обичаен диаметър на точката"),
    ("Fit", "Сглобка"),
    ("Interference", "Стегнатост"),
    ("Minimum Pressure Needed", "Необходимо най-малко налягане"),
    ("Maximum Allowed Pressure", "Допустимо най-голямо налягане"),
    (
        "Smallest Interference Needed",
        "Необходима най-малка стегнатост",
    ),
    (
        "Largest Interference Allowed",
        "Допустима най-голяма стегнатост",
    ),
    ("Pressure", "Налягане"),
    ("Torque Capacity", "Предаван въртящ момент"),
    ("Axial Capacity", "Предавана осова сила"),
    ("Press-in Force", "Сила на запресоване"),
    ("Hub Stress", "Напрежение в главината"),
    ("Shaft Stress", "Напрежение във вала"),
    (
        "Hub Heating Temperature",
        "Температура на нагряване на главината",
    ),
    (
        "Shaft Cooling Temperature",
        "Температура на охлаждане на вала",
    ),
    ("Suggested Fit", "Предложена сглобка"),
    ("Cone Angle", "Ъгъл на конуса"),
    ("Minor Diameter", "Малък диаметър"),
    ("Mean Diameter", "Среден диаметър"),
    ("Axial Force Needed", "Необходима осова сила"),
    ("Contact Pressure", "Контактно налягане"),
    ("Self-Locking", "Самозадържане"),
    ("Release Force", "Сила за освобождаване"),
    ("Yes", "Да"),
    ("No", "Не"),
    ("Lead", "Ход"),
    ("Helix Angle", "Ъгъл на подема"),
    ("Friction Angle", "Ъгъл на триене"),
    ("Torque to Raise", "Момент при повдигане"),
    ("Torque to Lower", "Момент при спускане"),
    ("Efficiency", "Коефициент на полезно действие"),
    ("Axial Force from the Torque", "Осова сила от момента"),
    ("Axial Stress", "Осово напрежение"),
    ("Torsional Stress", "Напрежение на усукване"),
    ("Safety against Yield", "Сигурност срещу провлачане"),
    ("Thread Pressure", "Налягане в резбата"),
    ("Slenderness", "Стройност"),
    ("Critical Force", "Критична сила"),
    ("Safety against Buckling", "Сигурност срещу изкълчване"),
    ("Smallest Standard Thread", "Най-малка стандартна резба"),
    ("Yield Strength Needed", "Необходима граница на провлачане"),
    ("Kind of Fit", "Вид сглобка"),
    ("Hole Deviations", "Отклонения на отвора"),
    ("Shaft Deviations", "Отклонения на вала"),
    ("Hole Limits", "Гранични размери на отвора"),
    ("Shaft Limits", "Гранични размери на вала"),
    ("Largest Clearance", "Най-голяма хлабина"),
    ("Smallest Clearance", "Най-малка хлабина"),
    ("Fit Tolerance", "Допуск на сглобката"),
    ("Within the Required Clearance", "В изискваната хлабина"),
    ("Preferred Fits Within", "Предпочитани сглобки в нея"),
    ("Clearance fit", "Сглобка с хлабина"),
    ("Transition fit", "Преходна сглобка"),
    ("Interference fit", "Сглобка със стегнатост"),
    ("Welds", "Заварки"),
    ("Calculators", "Калкулатори"),
    (
        "Static strength of the weld's throat by statics; normal and shear stresses combined by distortion energy against Sy / nS. Fatigue is not checked.",
        "Статична якост на сечението на шева по статиката; нормалното и тангенциалното напрежение се съчетават по енергията на формоизменение спрямо Sy / nS. Умора не се проверява.",
    ),
    (
        "Lamé's thick cylinders (Kimball and Barr §74): pressure from the interference, torque and axial force by friction, yield by distortion energy, heating by Machinery's Handbook (1924).",
        "Дебелостенни цилиндри на Ламе (Kimball and Barr §74); налягане от стегнатостта, момент и осова сила чрез триене, провлачане по енергията на формоизменение, нагряване по Machinery's Handbook (1924).",
    ),
    (
        "The hub as a wedge on the cone; the axial force's normal and friction parts (Machinery's Handbook 1924, cone clutches).",
        "Главината като клин върху конуса; нормалната съставка и триенето от осовата сила (Machinery's Handbook 1924, конусни съединители).",
    ),
    (
        "Kimball and Barr (1909): the thread as an inclined plane with friction, the core in compression and torsion, the nut's thread pressure, Euler or Johnson buckling.",
        "Kimball and Barr (1909); резбата като наклонена равнина с триене, сърцевината на натиск и усукване, налягането в резбата на гайката, изкълчване по Ойлер или Джонсън.",
    ),
    (
        "ISO 286 deviations and the fit's clearance or interference.",
        "Отклонения по ISO 286 и хлабината или стегнатостта на сглобката.",
    ),
    (
        "Coiled Length at the Working Torque",
        "Дължина на навивките при работния момент",
    ),
    ("Cone Height", "Височина на конуса"),
    (
        "Deflection at the Minimum Torque",
        "Ъглова деформация при минималния момент",
    ),
    (
        "Deflection at the Working Torque",
        "Ъглова деформация при работния момент",
    ),
    (
        "Deflection to Cone Height",
        "Деформация спрямо височината на конуса",
    ),
    ("Deformation Energy", "Енергия на деформацията"),
    ("Diameter Ratio", "Отношение на диаметрите"),
    ("Discs in the Set", "Дискове в пакета"),
    ("Force", "Сила"),
    ("Free Angle Between Arms", "Свободен ъгъл между рамената"),
    ("Free Length", "Свободна дължина"),
    ("Height to Thickness", "Височина към дебелина"),
    (
        "Inside Diameter at the Working Torque",
        "Вътрешен диаметър при работния момент",
    ),
    ("Installed Length L1", "Монтажна дължина L1"),
    (
        "Load at the Allowed Stress",
        "Сила при допустимото напрежение",
    ),
    ("Minimum Load F1", "Минимална сила F1"),
    ("Minimum Torque M1", "Минимален момент M1"),
    ("Rate", "Коравина"),
    ("Set Free Height", "Свободна височина на пакета"),
    ("Set Loaded Height", "Височина на натоварения пакет"),
    ("Set Stroke", "Ход на пакета"),
    ("Spring Index", "Индекс на пружината"),
    ("Spring Mass", "Маса на пружината"),
    (
        "Stress at the Initial Tension",
        "Напрежение при началното натягане",
    ),
    (
        "Stress at the Minimum Load",
        "Напрежение при минималната сила",
    ),
    (
        "Stress at the Minimum Torque",
        "Напрежение при минималния момент",
    ),
    (
        "Stress at the Working Load",
        "Напрежение при работната сила",
    ),
    (
        "Stress at the Working Torque",
        "Напрежение при работния момент",
    ),
    (
        "Torque at the Allowed Stress",
        "Момент при допустимото напрежение",
    ),
    ("Total Hook Length", "Обща дължина на куките"),
    ("Wire Length", "Дължина на телта"),
    ("Working Length L8", "Работна дължина L8"),
    ("Working Load F8", "Работна сила F8"),
    ("Working Stroke", "Работен ход"),
    ("Working Torque M8", "Работен момент M8"),
    (
        "Kimball and Barr, Elements of Machine Design, §43 (pull springs as push springs, torsion of the wire, no curvature correction); allowed stress two thirds of eq. 12 per Machinery's Handbook 1924 unless typed; the hooks are not checked",
        "Kimball и Barr, Elements of Machine Design, §43 (теглителните пружини като натискови, усукване на телта, без корекция за кривината); допустимо напрежение две трети от ур. 12 по Machinery's Handbook 1924, освен ако е въведено; куките не се проверяват",
    ),
    (
        "Kimball and Barr, Elements of Machine Design, §44 (after Reuleaux): the coils bend, ϑ = M·l / (E·I), σ = M / Z; arms rigid, no curvature correction; allowed stress 50 000 psi (§41) unless typed",
        "Kimball и Barr, Elements of Machine Design, §44 (по Reuleaux): навивките се огъват, ϑ = M·l / (E·I), σ = M / Z; рамената са твърди, без корекция за кривината; допустимо напрежение 50 000 psi (§41), освен ако е въведено",
    ),
    (
        "Geometry only; the disc's load–deflection relation is in no free source, so no force or stress is calculated",
        "Само геометрия; зависимостта сила–деформация на диска не е дадена в свободен източник, затова сила и напрежение не се изчисляват",
    ),
    (
        "Extension Spring Design (sizes from the loads) comes later; the spring is checked as typed",
        "Extension Spring Design (размери от силите) идва по-късно; пружината се проверява както е въведена",
    ),
    (
        "Torsion Spring Design (sizes from the loads) comes later; the spring is checked as typed",
        "Torsion Spring Design (размери от моментите) идва по-късно; пружината се проверява както е въведена",
    ),
    (
        "Warning: the installed length is shorter than the free length; the spring is loose there",
        "Внимание: монтажната дължина е по-малка от свободната; там пружината е хлабава",
    ),
    (
        "Warning: the minimum load is below the initial tension; the spring stays at its free length",
        "Внимание: минималната сила е под началното натягане; пружината остава със свободната си дължина",
    ),
    (
        "The washer deflection is more than the cone height; the disc would be past flat",
        "Деформацията на шайбата е по-голяма от височината на конуса; дискът би минал отвъд плоското положение",
    ),
    (
        "the coils close on the rod",
        "навивките се затварят върху пръта",
    ),
    (
        "not calculated (no free source)",
        "не се изчислява (няма свободен източник)",
    ),
    (
        "Type of Strength Calculation",
        "Вид на якостното изчисление",
    ),
    ("Bolt Diameter Design", "Проектиране на диаметъра на болта"),
    ("Bolt Number Design", "Проектиране на броя болтове"),
    ("Bolt Material Design", "Проектиране на материала на болта"),
    ("Check Calculation", "Проверочно изчисление"),
    ("Loads", "Натоварвания"),
    ("Max. Axial Force", "Макс. осова сила"),
    ("Max. Tangent Force", "Макс. тангенциална сила"),
    ("Tightness Factor", "Коефициент на плътност"),
    ("Force Input Factor", "Коефициент на въвеждане на силата"),
    (
        "Joint Friction Factor",
        "Коефициент на триене в съединението",
    ),
    ("Required Safety Factor", "Изискван коефициент на сигурност"),
    ("Preload Scatter", "Разсейване на предварителното натягане"),
    ("Plates Material", "Материал на плочите"),
    ("From the parts", "От детайлите"),
    ("Functional Width", "Функционална ширина"),
    ("Number of Bolts", "Брой болтове"),
    ("Bolt Material", "Материал на болта"),
    ("Yield Strength", "Граница на провлачане"),
    ("Tensile Strength", "Якост на опън"),
    ("Allowable Thread Pressure", "Допустимо налягане в резбата"),
    ("Thread Friction Factor", "Коефициент на триене в резбата"),
    ("Head Friction Factor", "Коефициент на триене под главата"),
    ("Fatigue Calculation", "Изчисление на умора"),
    ("Load Type", "Вид на натоварването"),
    ("Pulsating (0 to max)", "Пулсиращо (0 до макс.)"),
    ("Alternating (± max)", "Знакопроменливо (± макс.)"),
    ("Fatigue Limit", "Граница на умора"),
    (
        "Fatigue Stress Concentration",
        "Концентрация на напрежения при умора",
    ),
    ("Required Fatigue Safety", "Изисквана сигурност при умора"),
    ("Tensile Stress Area", "Площ на напречното сечение при опън"),
    ("Nut Factor", "Коефициент на въртящия момент"),
    ("Bolt Stiffness", "Коравина на болта"),
    ("Joint Stiffness", "Коравина на съединението"),
    ("Load Factor", "Коефициент на натоварване"),
    ("Required Clamping Force", "Необходима сила на притягане"),
    ("Prestress Force", "Сила на предварително натягане"),
    (
        "Maximum Prestress Force",
        "Максимална сила на предварително натягане",
    ),
    ("Working Force", "Работна сила"),
    ("Tightening Moment", "Момент на затягане"),
    ("Tensile Stress", "Напрежение на опън"),
    ("Torsion Stress", "Напрежение на усукване"),
    (
        "Stress from Maximum Force",
        "Напрежение от максималната сила",
    ),
    ("Safety in Tightening", "Сигурност при затягане"),
    ("Safety in Operation", "Сигурност при работа"),
    (
        "Bolt Thread Stripping Safety",
        "Сигурност срещу срязване на резбата на болта",
    ),
    (
        "Nut Thread Stripping Safety",
        "Сигурност срещу срязване на резбата на гайката",
    ),
    (
        "Tapped Thread Stripping Safety",
        "Сигурност срещу срязване на нарязаната резба",
    ),
    ("Pressure under the Head", "Налягане под главата"),
    ("Separation Safety", "Сигурност срещу разтваряне"),
    ("Fatigue Safety", "Сигурност при умора"),
    ("Stress Amplitude", "Амплитуда на напрежението"),
    ("Mean Stress", "Средно напрежение"),
    ("Allowed Amplitude", "Допустима амплитуда"),
    ("Proposed Diameter", "Предложен диаметър"),
    ("Proposed Number of Bolts", "Предложен брой болтове"),
    ("Proposed Bolt Material", "Предложен материал на болта"),
    (
        "NASA RP-1228 nut factor, NASA TM-106943 preloaded joint (45° cones, loading plane n), Goodman line for fatigue",
        "Коефициент на момента по NASA RP-1228, предварително натегнато съединение по NASA TM-106943 (конуси 45°, равнина на натоварване n), линия на Goodman за умора",
    ),
    (
        "no load: enter the forces the connection carries",
        "няма натоварване: въведете силите, които съединението поема",
    ),
    (
        "set the loads and materials, the results below follow them",
        "задайте натоварванията и материалите, резултатите отдолу ги следват",
    ),
    (
        "pick the placement: the plates along the bolt give the joint",
        "изберете разположението: плочите по болта определят съединението",
    ),
    (
        "choose a thread and a diameter",
        "изберете резба и диаметър",
    ),
    (
        "no diameter of the thread type passes every check",
        "нито един диаметър от този вид резба не издържа всички проверки",
    ),
    (
        "no number of bolts up to 100 passes every check",
        "никой брой болтове до 100 не издържа всички проверки",
    ),
    (
        "no property class up to 12.9 passes every check",
        "нито един клас на якост до 12.9 не издържа всички проверки",
    ),
    (
        "Sets the panel to the proposal of the design mode",
        "Задава в панела предложението на режима на проектиране",
    ),
];

/// Results' values with words in them (`{}` = any text, kept).
const VALUE_PATTERNS: &[(&str, &str)] = &[
    (
        "the weld's stress {} MPa exceeds the allowable {} MPa",
        "напрежението в шева {} MPa надхвърля допустимите {} MPa",
    ),
    (
        "the smallest interference {} does not carry the load (needs {})",
        "най-малката стегнатост {} не предава товара (нужни са {})",
    ),
    (
        "the largest interference {} yields a part (at most {})",
        "най-голямата стегнатост {} пластифицира детайл (най-много {})",
    ),
    (
        "the pressure {} MPa exceeds the allowable {} MPa",
        "налягането {} MPa надхвърля допустимите {} MPa",
    ),
    (
        "the screw buckles at {} N: safety {} below {}",
        "винтът се изкълчва при {} N; сигурност {} под {}",
    ),
    (
        "the safety against yield {} is below {}",
        "сигурността срещу провлачане {} е под {}",
    ),
    (
        "the thread pressure {} MPa exceeds the allowable {} MPa (a taller nut)",
        "налягането в резбата {} MPa надхвърля допустимите {} MPa (по-висока гайка)",
    ),
    (
        "The joint cannot be drawn: {}",
        "Съединението не може да се начертае: {}",
    ),
    ("stress {} of {} allowed", "напрежение {} от допустими {}"),
    (
        "deflection {} of {} h0 allowed",
        "деформация {} от допустими {} h0",
    ),
    (
        "{} ({} in series × {} in parallel)",
        "{} ({} последователно × {} паралелно)",
    ),
    (
        "The coils close on the Ø{} rod under the working torque",
        "Навивките се затварят върху пръта Ø{} при работния момент",
    ),
    ("{} at {}", "{} при {}"),
    (
        "the bolt yields while tightening: safety {} below {}",
        "болтът провлачва при затягане: сигурност {} под {}",
    ),
    (
        "the bolt is overloaded in service: safety {} below {}",
        "болтът е претоварен при работа: сигурност {} под {}",
    ),
    (
        "the thread pressure {} MPa exceeds {} MPa: a longer nut or engagement",
        "налягането в резбата {} MPa надхвърля {} MPa: по-дълга гайка или по-дълго завиване",
    ),
    (
        "the head presses {} MPa into the plate, which bears {} MPa: add a washer",
        "главата натиска плочата с {} MPa, а тя поема {} MPa: добавете шайба",
    ),
    (
        "the plates come close to separating: safety {} below {}",
        "плочите са близо до разтваряне: сигурност {} под {}",
    ),
    (
        "the bolt's thread may fail in fatigue: safety {} below {}",
        "резбата на болта може да се разруши от умора: сигурност {} под {}",
    ),
    (
        "the preload needs {} % of the bolt's yield load: a larger bolt or more bolts",
        "предварителното натягане изисква {} % от товара на провлачане на болта: по-голям болт или повече болтове",
    ),
    ("Use {} bolts", "Използвай {} болта"),
    ("Use {}", "Използвай {}"),
];

/// A result's value, warning or note in the hint language: an entry of the
/// table, else the first of [`VALUE_PATTERNS`] it fits; else as it is.
pub fn tr_value(s: &str) -> Cow<'_, str> {
    if !bulgarian() {
        return Cow::Borrowed(s);
    }
    if let Some((_, bg)) = TABLE.iter().find(|(en, _)| *en == s) {
        return Cow::Borrowed(bg);
    }
    for (en, bg) in VALUE_PATTERNS {
        if let Some(caps) = captures(en, s) {
            let mut out = String::new();
            let mut caps = caps.into_iter();
            for (k, piece) in bg.split("{}").enumerate() {
                if k > 0 {
                    out.push_str(caps.next().unwrap_or_default());
                }
                out.push_str(piece);
            }
            return Cow::Owned(out);
        }
    }
    Cow::Borrowed(s)
}

/// The texts `s` holds where `pattern` has `{}`, its other pieces in order;
/// `None` when it does not fit or a hole is empty.
fn captures<'a>(pattern: &str, s: &'a str) -> Option<Vec<&'a str>> {
    let pieces: Vec<&str> = pattern.split("{}").collect();
    let (first, last) = (pieces.first()?, pieces.last()?);
    let mut rest = s.strip_prefix(first)?;
    if pieces.len() == 1 {
        return rest.is_empty().then(Vec::new);
    }
    rest = rest.strip_suffix(last)?;
    let mut caps = Vec::new();
    for piece in &pieces[1..pieces.len() - 1] {
        let at = rest.find(piece)?;
        caps.push(&rest[..at]);
        rest = &rest[at + piece.len()..];
    }
    caps.push(rest);
    caps.iter().all(|c| !c.is_empty()).then_some(caps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_no_duplicates_and_keeps_command_names() {
        for (i, (en, bg)) in TABLE.iter().enumerate() {
            assert!(
                TABLE[i + 1..].iter().all(|(e, _)| e != en),
                "duplicate: {en}"
            );
            // "Command: …" keeps its English command name.
            if let Some((cmd, _)) = en.split_once(": ")
                && cmd.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ')
                && cmd.chars().next().is_some_and(char::is_uppercase)
                && !matches!(
                    cmd,
                    "Centre" | "Base point" | "Targets" | "Left" | "Warning"
                )
            {
                assert!(bg.starts_with(cmd), "{en} -> {bg}");
            }
        }
    }

    /// The Calculations folders of the mechanical calculators are translated.
    #[test]
    fn calculator_record_folders_are_translated() {
        use crate::design::explain_mech as m;
        for kind in [
            m::TOLERANCE,
            m::STACK,
            m::SPLIT_HUB,
            m::SLOTTED_HUB,
            m::DRUM,
            m::DISC,
            m::CONE_BRAKE,
            m::BAND,
            m::BEARING_CALC,
        ] {
            let title = crate::design::record::kind_title(kind);
            assert!(TABLE.iter().any(|(en, _)| *en == title), "{title}");
        }
    }

    /// A value fits a pattern piece by piece; the Bulgarian keeps its holes.
    #[test]
    fn value_patterns_fit_and_keep_their_holes() {
        assert_eq!(
            captures("stress {} of {} allowed", "stress 537 of 1278 MPa allowed"),
            Some(vec!["537", "1278 MPa"])
        );
        assert_eq!(
            captures(
                "{} ({} in series × {} in parallel)",
                "8 (4 in series × 2 in parallel)"
            ),
            Some(vec!["8", "4", "2"])
        );
        assert_eq!(
            captures("stress {} of {} allowed", "stress  of 5 allowed"),
            None
        );
        assert_eq!(captures("{} at {}", "12.5 N"), None);
        for (en, bg) in VALUE_PATTERNS {
            assert_eq!(en.matches("{}").count(), bg.matches("{}").count(), "{en}");
        }
    }
}
