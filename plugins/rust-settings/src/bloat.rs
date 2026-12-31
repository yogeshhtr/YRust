//! The apps that came with Windows or with the computer ("Preinstalled apps" on the Apps page): what is present, what each one
//! is for, and removing the ones picked. For this user it needs no administrator rights; for every user it goes through one UAC
//! prompt (`--bloat`, see `run_cli`) and also takes the app out of the image, so that new users do not get it.
//! Only apps of `APPS` are ever offered or removed, never the parts Windows needs (`tests::windows_parts_are_never_offered`).
//! Which apps are safe to remove follows Win11Debloat's list (Raphire, MIT, see data/NOTICES.md); the texts and the code are our own.
use super::{Row, note, ping, sys};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use windows::{
    ApplicationModel::{Package, PackageSignatureKind},
    Management::Deployment::{PackageManager, RemovalOptions},
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
    core::HSTRING,
};
use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

/// One removable app.
struct App {
    /// The package's name; "maker." stands for every app of that maker, a name without a dot follows any maker.
    id: &'static str,
    name: &'static str,
    ru: &'static str,
    en: &'static str,
    /// Nothing else needs it; false: some people use it.
    spare: bool,
}

const fn spare(id: &'static str, name: &'static str, ru: &'static str, en: &'static str) -> App {
    App { id, name, ru, en, spare: true }
}

const fn choice(id: &'static str, name: &'static str, ru: &'static str, en: &'static str) -> App {
    App { id, name, ru, en, spare: false }
}

const GAME: (&str, &str) = ("Игра из рекламы Windows", "A game Windows advertises");
const VIDEO: (&str, &str) = ("Платный видеосервис", "A paid video service");
const MAKER: (&str, &str) = ("Программа изготовителя: может управлять клавишами, вентиляторами или обновлениями", "From the computer's maker: it may control keys, fans or updates");

#[rustfmt::skip]
const APPS: &[App] = &[
    spare("Clipchamp.Clipchamp", "Clipchamp", "Видеоредактор", "Video editor"),
    spare("Microsoft.3DBuilder", "3D Builder", "Модели для 3D-печати", "Models for 3D printing"),
    spare("Microsoft.549981C3F5F10", "Cortana", "Старый голосовой помощник", "The old voice assistant"),
    spare("Microsoft.BingFinance", "Finance", "Биржевые новости", "Stock market news"),
    spare("Microsoft.BingFoodAndDrink", "Food & Drink", "Рецепты", "Recipes"),
    spare("Microsoft.BingHealthAndFitness", "Health & Fitness", "Новости о здоровье", "Health news"),
    spare("Microsoft.BingNews", "News", "Новости с рекламой", "News with advertising"),
    spare("Microsoft.BingSports", "Sports", "Новости спорта", "Sports news"),
    spare("Microsoft.BingTranslator", "Translator", "Переводчик", "Translator"),
    spare("Microsoft.BingTravel", "Travel", "Идеи для поездок", "Travel ideas"),
    spare("Microsoft.BingWeather", "Weather", "Погода", "Weather"),
    spare("Microsoft.Copilot", "Copilot", "Помощник Microsoft", "Microsoft's assistant"),
    spare("Microsoft.Windows.Ai.Copilot.Provider", "Copilot provider", "Часть Copilot", "A part of Copilot"),
    spare("Microsoft.Windows.AIHub", "AI Hub", "Реклама функций ИИ", "Advertises AI features"),
    spare("Microsoft.PCManager", "PC Manager", "Очистка и реклама", "A cleaner with advertising"),
    spare("Microsoft.MicrosoftPCManager", "PC Manager", "Очистка и реклама", "A cleaner with advertising"),
    spare("Microsoft.Getstarted", "Tips", "Советы по Windows", "Tips about Windows"),
    spare("Microsoft.Messaging", "Messaging", "Старые сообщения", "The old messages app"),
    spare("Microsoft.Microsoft3DViewer", "3D Viewer", "Просмотр 3D-моделей", "Shows 3D models"),
    spare("Microsoft.MicrosoftJournal", "Journal", "Заметки пером", "Notes with a pen"),
    spare("Microsoft.MicrosoftOfficeHub", "Microsoft 365", "Ярлык и реклама Office, не сам Office", "A launcher that advertises Office, not Office itself"),
    spare("Microsoft.MicrosoftPowerBIForWindows", "Power BI", "Отчёты для компаний", "Business reports"),
    spare("Microsoft.MicrosoftSolitaireCollection", "Solitaire Collection", "Карточные игры с рекламой", "Card games with advertising"),
    spare("Microsoft.MixedReality.Portal", "Mixed Reality Portal", "Для шлемов, которых Windows больше не поддерживает", "For headsets Windows no longer supports"),
    spare("Microsoft.NetworkSpeedTest", "Network Speed Test", "Проверка скорости сети", "Measures the network speed"),
    spare("Microsoft.Office.OneNote", "OneNote for Windows 10", "Старая версия OneNote", "The old version of OneNote"),
    spare("Microsoft.Office.Sway", "Sway", "Презентации в сети", "Presentations on the web"),
    spare("Microsoft.OneConnect", "Mobile Plans", "Продаёт мобильный интернет", "Sells mobile data"),
    spare("Microsoft.People", "People", "Старые контакты", "The old contacts app"),
    spare("Microsoft.Print3D", "Print 3D", "3D-печать", "3D printing"),
    spare("Microsoft.PowerAutomateDesktop", "Power Automate", "Автоматизация для компаний", "Automation for companies"),
    spare("Microsoft.SkypeApp", "Skype", "Skype закрыт", "Skype has shut down"),
    spare("Microsoft.Wallet", "Wallet", "Старый кошелёк", "The old wallet"),
    spare("Microsoft.Windows.DevHome", "Dev Home", "Для разработчиков, больше не развивается", "For developers, no longer developed"),
    spare("Microsoft.WindowsFeedbackHub", "Feedback Hub", "Отзывы для Microsoft", "Sends feedback to Microsoft"),
    spare("Microsoft.WindowsMaps", "Maps", "Карты, больше не работают", "Maps, no longer served"),
    spare("microsoft.windowscommunicationsapps", "Mail and Calendar", "Старая почта, заменена Outlook", "The old mail app, replaced by Outlook"),
    spare("Microsoft.XboxApp", "Xbox Console Companion", "Старое приложение Xbox", "The old Xbox app"),
    spare("Microsoft.ZuneVideo", "Movies & TV", "Видеоплеер и магазин фильмов", "Video player and film shop"),
    spare("MicrosoftTeams", "Teams (personal)", "Старый Teams для дома", "The old Teams for home"),
    spare("king.com.", "King game", GAME.0, GAME.1),
    spare("Asphalt8Airborne", "Asphalt 8", GAME.0, GAME.1),
    spare("CaesarsSlotsFreeCasino", "Caesars Slots", GAME.0, GAME.1),
    spare("COOKINGFEVER", "Cooking Fever", GAME.0, GAME.1),
    spare("DisneyMagicKingdoms", "Disney Magic Kingdoms", GAME.0, GAME.1),
    spare("FarmVille2CountryEscape", "FarmVille 2", GAME.0, GAME.1),
    spare("Asphalt8AirborneWP", "Asphalt 8", GAME.0, GAME.1),
    spare("HiddenCity", "Hidden City", GAME.0, GAME.1),
    spare("HiddenCityMysteryofShadows", "Hidden City", GAME.0, GAME.1),
    spare("MarchofEmpires", "March of Empires", GAME.0, GAME.1),
    spare("flaregamesGmbH.RoyalRevolt", "Royal Revolt", GAME.0, GAME.1),
    spare("flaregamesGmbH.RoyalRevolt2", "Royal Revolt 2", GAME.0, GAME.1),
    spare("NYTCrossword", "NYT Crossword", GAME.0, GAME.1),
    spare("LinkedInforWindows", "LinkedIn", "Ярлык сайта", "A shortcut to the website"),
    spare("Flipboard", "Flipboard", "Новости", "News"),
    spare("PicsArt-PhotoStudio", "Picsart", "Фоторедактор", "Photo editor"),
    spare("AdobeSystemsIncorporated.AdobePhotoshopExpress", "Photoshop Express", "Простой фоторедактор", "A simple photo editor"),
    spare("PhototasticCollage", "Phototastic Collage", "Коллажи", "Photo collages"),
    spare("PolarrPhotoEditorAcademicEdition", "Polarr", "Фоторедактор", "Photo editor"),
    spare("ActiproSoftwareLLC.", "Code Writer", "Редактор кода из рекламы Windows", "A code editor Windows advertises"),
    spare("ACGMediaPlayer", "ACG Player", "Видеоплеер", "Video player"),
    spare("Sidia.LiveWallpaper", "Live Wallpaper", "Живые обои изготовителя", "The maker's live wallpaper"),
    spare("Microsoft.MSPaint", "Paint 3D", "Больше не развивается; обычный Paint остаётся", "No longer developed; the normal Paint stays"),
    spare("Microsoft.SurfaceHub", "Surface Hub", "Для экранов в переговорных", "For meeting room screens"),
    spare("WinZipUniversal", "WinZip", "Пробная версия архиватора", "A trial archiver"),
    spare("CyberLinkMediaSuiteEssentials", "CyberLink Media Suite", "Пробная версия плеера", "A trial media player"),
    choice("Amazon.com.Amazon", "Amazon", "Магазин", "The shop"),
    choice("AmazonVideo.PrimeVideo", "Prime Video", VIDEO.0, VIDEO.1),
    choice("Disney.37853FC22B2CE", "Disney+", VIDEO.0, VIDEO.1),
    choice("4DF9E0F8.Netflix", "Netflix", VIDEO.0, VIDEO.1),
    choice("HULULLC.HULUPLUS", "Hulu", VIDEO.0, VIDEO.1),
    choice("BytedancePte.Ltd.TikTok", "TikTok", "Короткие видео", "Short videos"),
    choice("FACEBOOK.FACEBOOK", "Facebook", "Социальная сеть", "Social network"),
    choice("Facebook.Instagram", "Instagram", "Социальная сеть", "Social network"),
    choice("Facebook.InstagramBeta", "Instagram (beta)", "Социальная сеть", "Social network"),
    choice("5319275A.WhatsAppDesktop", "WhatsApp", "Сообщения и звонки", "Messages and calls"),
    choice("SpotifyAB.SpotifyMusic", "Spotify", "Музыка", "Music"),
    choice("PandoraMediaInc.", "Pandora", "Музыка", "Music"),
    choice("iHeartRadio", "iHeartRadio", "Радио", "Radio"),
    choice("TuneInRadio", "TuneIn", "Радио", "Radio"),
    choice("SlingTV", "Sling TV", VIDEO.0, VIDEO.1),
    choice("OneCalendar", "One Calendar", "Календарь", "Calendar"),
    choice("AutodeskSketchBook", "SketchBook", "Рисование", "Drawing"),
    choice("Duolingo-LearnLanguagesforFree", "Duolingo", "Изучение языков", "Learning languages"),
    choice("DrawboardPDF", "Drawboard PDF", "Пометки в PDF", "Notes on PDF files"),
    choice("AdobeSystemsIncorporated.AdobeCreativeCloudExpress", "Adobe Express", "Простая графика", "Simple graphics"),
    choice("Microsoft.BingSearch", "Bing search", "Результаты из интернета в поиске Windows", "Web results in Windows Search"),
    choice("Microsoft.GamingApp", "Xbox", "Игры и Game Pass", "Games and Game Pass"),
    choice("Microsoft.XboxGamingOverlay", "Game Bar", "Запись игр по Win+G; некоторые игры её просят", "Records games with Win+G; some games ask for it"),
    choice("Microsoft.XboxGameOverlay", "Game Bar plug-in", "Старая часть Game Bar", "An old part of Game Bar"),
    choice("Microsoft.M365Companions", "Microsoft 365 companions", "Люди, файлы и календарь для работы", "People, files and calendar for work"),
    choice("Microsoft.OutlookForWindows", "Outlook (new)", "Почта и календарь", "Mail and calendar"),
    choice("MSTeams", "Microsoft Teams", "Звонки и встречи", "Calls and meetings"),
    choice("Microsoft.MicrosoftStickyNotes", "Sticky Notes", "Заметки; сначала проверьте, что они сохранены в аккаунте", "Notes; first check they are saved in your account"),
    choice("MicrosoftCorporationII.MicrosoftFamily", "Family", "Родительский контроль", "Parental controls"),
    choice("Microsoft.Todos", "To Do", "Список дел", "Task list"),
    choice("Microsoft.Whiteboard", "Whiteboard", "Доска для рисования", "A board to draw on"),
    choice("Microsoft.WindowsAlarms", "Clock", "Будильники и таймеры", "Alarms and timers"),
    choice("Microsoft.WindowsCamera", "Camera", "Снимки с веб-камеры", "Pictures from the webcam"),
    choice("Microsoft.WindowsSoundRecorder", "Sound Recorder", "Запись с микрофона", "Records the microphone"),
    choice("Microsoft.ZuneMusic", "Media Player", "Музыка и видео", "Music and video"),
    choice("Microsoft.YourPhone", "Phone Link", "Связь с телефоном", "Links your phone"),
    choice("MicrosoftWindows.CrossDevice", "Cross Device", "Файлы и камера телефона; нужно для Phone Link", "The phone's files and camera; Phone Link needs it"),
    choice("MicrosoftCorporationII.QuickAssist", "Quick Assist", "Удалённая помощь", "Remote help"),
    choice("MicrosoftCorporationII.Windows365", "Windows App", "Облачные компьютеры", "Cloud computers"),
    choice("Microsoft.RemoteDesktop", "Remote Desktop", "Старое приложение удалённого доступа", "The old remote desktop app"),
    choice("Microsoft.StartExperiencesApp", "Start Experiences", "Новости и погода для виджетов", "News and weather for Widgets"),
    choice("MicrosoftWindows.Client.WebExperience", "Windows Widgets", "Панель виджетов Windows; виджеты YRust не зависят от неё", "Windows' own widget board; YRust's widgets do not need it"),
    choice("Microsoft.WidgetsPlatformRuntime", "Widgets platform", "Нужна панели виджетов Windows", "Needed by Windows' widget board"),
    choice("AD2F1837.", "HP", MAKER.0, MAKER.1),
    choice("AcerIncorporated.", "Acer", MAKER.0, MAKER.1),
    choice("B9ECED6F.", "ASUS", MAKER.0, MAKER.1),
    choice("DellInc.", "Dell", MAKER.0, MAKER.1),
    choice("E046963F.", "Lenovo", MAKER.0, MAKER.1),
    choice("E0469640.", "Lenovo", MAKER.0, MAKER.1),
    choice("LenovoCompanyLimited.", "Lenovo", MAKER.0, MAKER.1),
    choice("LGElectronics.", "LG", MAKER.0, MAKER.1),
    choice("9426MICRO-STARINTERNATION.", "MSI", MAKER.0, MAKER.1),
    choice("SAMSUNGELECTRONICSCO.LTD.", "Samsung", MAKER.0, MAKER.1),
    choice("SAMSUNGELECTRONICSCoLtd.", "Samsung", MAKER.0, MAKER.1),
];

fn matches(package: &str, id: &str) -> bool {
    let (p, i) = (package.to_ascii_lowercase(), id.to_ascii_lowercase());
    if i.ends_with('.') {
        return p.starts_with(&i);
    }
    p == i || (!i.contains('.') && p.strip_suffix(&i).is_some_and(|rest| rest.ends_with('.')))
}

fn app_of(package: &str) -> Option<&'static App> {
    APPS.iter().find(|a| matches(package, a.id))
}

/// The entry of a package family ("name_publisher"); None for anything that is not on the list or is no family at all.
fn app_of_family(family: &str) -> Option<&'static App> {
    let ok = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'));
    let (name, publisher) = family.rsplit_once('_')?;
    if ok(name) && ok(publisher) { app_of(name) } else { None }
}

/// An app of the list that is on this computer.
#[derive(Clone)]
struct Found {
    family: String,
    name: String,
    what: &'static str,
    spare: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Me,
    Everyone,
}

/// What a row of the page does.
#[derive(Clone)]
pub enum Do {
    Open,
    Close,
    Pick(String),
    /// Picks every app nothing else needs.
    PickSpare,
    /// Removes the picked ones for this user.
    Remove,
    /// Removes them for every user, with administrator rights.
    RemoveAll,
    /// The page of a removed app in the Microsoft Store.
    Store(String),
}

#[derive(Clone)]
struct State {
    busy: bool,
    found: Option<Vec<Found>>, // None: not looked yet
    picked: Vec<String>,       // families
}

static OPEN: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<State> = Mutex::new(State { busy: false, found: None, picked: Vec::new() });

/// The families removed here, for the way back; ";" between them.
const REMOVED: &str = "RemovedApps";

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn is_open() -> bool {
    OPEN.load(Relaxed)
}

pub fn close() {
    OPEN.store(false, Relaxed);
    with(|s| s.picked.clear());
}

/// `job` on its own thread, one at a time; the page is read again when it ends.
fn start(job: impl FnOnce() + Send + 'static) {
    if with(|s| std::mem::replace(&mut s.busy, true)) {
        return;
    }
    std::thread::spawn(move || {
        job();
        with(|s| s.busy = false);
        ping();
    });
}

pub fn run(what: Do) {
    match what {
        Do::Open => {
            OPEN.store(true, Relaxed);
            start(look);
        }
        Do::Close => close(),
        Do::Pick(family) => with(|s| match s.picked.iter().position(|p| *p == family) {
            Some(i) => _ = s.picked.remove(i),
            None => s.picked.push(family),
        }),
        Do::PickSpare => with(|s| {
            let spare: Vec<String> = s.found.iter().flatten().filter(|f| f.spare).map(|f| f.family.clone()).collect();
            for f in spare {
                if !s.picked.contains(&f) {
                    s.picked.push(f);
                }
            }
        }),
        Do::Remove => remove(Scope::Me),
        Do::RemoveAll => remove(Scope::Everyone),
        Do::Store(family) => _ = yrust_common::launch::store_page(&family),
    }
}

fn manager() -> windows::core::Result<PackageManager> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    PackageManager::new()
}

/// (family, full name) of every package on the list, with the package itself.
fn listed(all: impl IntoIterator<Item = Package>) -> Vec<(String, String, Package)> {
    let mut v = Vec::new();
    for p in all {
        let Ok(id) = p.Id() else { continue };
        let (Ok(family), Ok(full)) = (id.FamilyName(), id.FullName()) else { continue };
        let family = family.to_string();
        // a part of Windows itself refuses to go; frameworks belong to other apps
        let part = p.SignatureKind().is_ok_and(|k| k == PackageSignatureKind::System) || p.IsFramework().unwrap_or(true);
        if !part && app_of_family(&family).is_some() {
            v.push((family, full.to_string(), p));
        }
    }
    v
}

fn mine(m: &PackageManager) -> windows::core::Result<Vec<(String, String, Package)>> {
    Ok(listed(m.FindPackagesByUserSecurityId(&HSTRING::new())?)) // "": the user this program runs as
}

/// Reads which apps of the list this user has.
fn look() {
    let r = manager().and_then(|m| mine(&m)).map(|all| {
        let mut found: Vec<Found> = Vec::new();
        for (family, _, p) in all {
            let Some(a) = app_of_family(&family) else { continue };
            if found.iter().any(|f| f.family == family) {
                continue;
            }
            // a maker's entry stands for many apps: their own names tell them apart
            let own = if a.id.ends_with('.') { p.DisplayName().map(|n| n.to_string()).unwrap_or_default() } else { String::new() };
            let name = if own.trim().is_empty() || own.starts_with("ms-resource:") { a.name.to_string() } else { own };
            found.push(Found { family, name, what: t!(a.ru, a.en), spare: a.spare });
        }
        found.sort_by_key(|f| f.name.to_lowercase());
        found
    });
    match r {
        Ok(found) => with(|s| {
            s.picked.retain(|p| found.iter().any(|f| f.family == *p));
            s.found = Some(found);
        }),
        Err(e) => {
            with(|s| s.found = Some(Vec::new()));
            note(tf!("Не удалось прочитать список: {}", "Could not read the list: {}", e.message()));
        }
    }
}

/// Removes `families` for the user this program runs as; how many failed.
fn remove_mine(families: &[String]) -> usize {
    let Ok(m) = manager() else { return families.len() };
    let Ok(all) = mine(&m) else { return families.len() };
    let gone = |family: &String| {
        all.iter().filter(|(f, ..)| f == family).all(|(_, full, _)| m.RemovePackageAsync(&HSTRING::from(full)).and_then(|a| a.join()).is_ok())
    };
    families.iter().filter(|f| !gone(f)).count()
}

/// The administrator's part of "for every user": the installed packages of all users, then the copy new users would get.
fn remove_everyone(families: &[String]) -> usize {
    let Ok(m) = manager() else { return families.len() };
    let Ok(all) = m.FindPackages().map(listed) else { return families.len() };
    let gone = |family: &String| {
        let every = all.iter().filter(|(f, ..)| f == family).all(|(_, full, _)| {
            m.RemovePackageWithOptionsAsync(&HSTRING::from(full), RemovalOptions::RemoveForAllUsers).and_then(|a| a.join()).is_ok()
        });
        // most apps from the Store are not in the image: that is no failure
        let _ = m.DeprovisionPackageForAllUsersAsync(&HSTRING::from(family)).and_then(|a| a.join());
        every
    };
    families.iter().filter(|f| !gone(f)).count()
}

/// `rust-settings --bloat <family>...`, started elevated by `remove`. Takes only what is on the list, whoever calls it.
pub fn run_cli(args: &[String]) -> i32 {
    if args.is_empty() || args.iter().any(|f| app_of_family(f).is_none()) {
        return 2;
    }
    i32::from(remove_everyone(args) > 0)
}

fn remove(scope: Scope) {
    let picked = with(|s| s.picked.clone());
    if picked.is_empty() {
        return;
    }
    start(move || {
        if scope == Scope::Me {
            remove_mine(&picked);
        } else {
            let args = std::iter::once("--bloat".to_string()).chain(picked.iter().cloned()).collect();
            if super::security::elevate(args).is_none() {
                note(t!("Отменено", "Cancelled").into());
                return;
            }
        }
        look(); // what is really gone counts, not what the calls said
        let left: Vec<String> = with(|s| s.found.iter().flatten().filter(|f| picked.contains(&f.family)).map(|f| f.name.clone()).collect());
        remember(&picked);
        note(if left.is_empty() {
            tf!("Удалено приложений: {}", "Apps removed: {}", picked.len())
        } else {
            tf!("Не удалось удалить: {}", "Could not remove: {}", left.join(", "))
        });
    });
}

/// Adds what was removed to the list of the way back.
fn remember(families: &[String]) {
    let mut all = removed();
    all.extend(families.iter().filter(|f| !all.contains(f)).cloned().collect::<Vec<_>>());
    sys::set_hkcu_string(super::SETTINGS_KEY, REMOVED, &all.join(";"));
}

fn removed() -> Vec<String> {
    parse_removed(&sys::string_long(HKEY_CURRENT_USER, super::SETTINGS_KEY, REMOVED).unwrap_or_default())
}

fn parse_removed(s: &str) -> Vec<String> {
    s.split(';').filter(|f| app_of_family(f).is_some()).map(String::from).collect()
}

/// The entry on the Apps page that leads here.
pub fn entry() -> [Row; 3] {
    [
        Row::Header(t!("Лишние приложения", "Apps you did not ask for").into()),
        Row::Item(t!("Предустановленные приложения", "Preinstalled apps").into(), t!("посмотреть и удалить", "see and remove").into(), super::Cmd::Bloat(Do::Open)),
        super::quiet::entry(),
    ]
}

pub fn rows(query: &str) -> Vec<Row> {
    let s = with(|s| s.clone());
    let mut rows = page(&s, &removed(), query);
    if query.is_empty() {
        rows.insert(1, super::quiet::entry()); // under "Back"
    }
    rows
}

fn page(s: &State, removed: &[String], query: &str) -> Vec<Row> {
    let item = |label: &str, value: String, what: Do| Row::Item(label.into(), value, super::Cmd::Bloat(what));
    let mut rows = vec![item(t!("Назад ко всем приложениям", "Back to all apps"), String::new(), Do::Close)];
    let found = match &s.found {
        Some(f) => f.as_slice(),
        None => &[],
    };
    if s.busy {
        rows.push(Row::Info(t!("Подождите", "Please wait").into(), if s.found.is_none() { t!("ищу приложения…", "looking for apps…") } else { t!("работаю…", "working…") }.into()));
    } else if found.is_empty() {
        rows.push(Row::Info(t!("Ничего лишнего", "Nothing left to remove").into(), t!("таких приложений нет", "none of these apps is here").into()));
    } else {
        let n = s.picked.len();
        if found.iter().any(|f| f.spare && !s.picked.contains(&f.family)) {
            rows.push(item(t!("Отметить ненужные", "Pick the ones nobody needs"), String::new(), Do::PickSpare));
        }
        if n == 0 {
            rows.push(Row::Info(t!("Удалить отмеченные", "Remove the picked apps").into(), t!("сначала отметьте приложения", "pick some apps first").into()));
        } else {
            let count = tf!("отмечено: {}", "picked: {}", n);
            rows.push(item(t!("Удалить для меня", "Remove for me"), count.clone(), Do::Remove));
            rows.push(item(t!("Удалить для всех пользователей", "Remove for every user"), count, Do::RemoveAll));
        }
    }
    let hit = |f: &&Found| query.is_empty() || f.name.to_lowercase().contains(query) || f.what.to_lowercase().contains(query);
    for (spare, title) in [(true, t!("Можно удалить смело", "Safe to remove")), (false, t!("Удаляйте, если не пользуетесь", "Remove if you do not use them"))] {
        let group: Vec<&Found> = found.iter().filter(|f| f.spare == spare).filter(hit).collect();
        if !group.is_empty() {
            rows.push(Row::Header(format!("{title} ({})", group.len())));
            rows.extend(group.into_iter().map(|f| Row::Bloat { family: f.family.clone(), name: f.name.clone(), what: f.what, on: s.picked.contains(&f.family) }));
        }
    }
    // the way back: the Store has a page for each
    let gone: Vec<&String> = removed.iter().filter(|r| !found.iter().any(|f| f.family == **r)).collect();
    if s.found.is_some() && !gone.is_empty() && query.is_empty() {
        rows.push(Row::Header(t!("Удалены здесь: вернуть из Microsoft Store", "Removed here: get back from the Microsoft Store").into()));
        for family in gone {
            // a maker's entry names only the maker: the package's own name says which app it was
            let Some(a) = app_of_family(family) else { continue };
            let name = if a.id.ends_with('.') { family.rsplit_once('_').map_or(a.name, |(n, _)| n) } else { a.name };
            rows.push(item(name, t!("открыть в магазине", "open in the Store").into(), Do::Store(family.clone())));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cmd;

    fn found(family: &str, name: &str, spare: bool) -> Found {
        Found { family: family.into(), name: name.into(), what: "текст", spare }
    }

    #[test]
    fn windows_parts_are_never_offered() {
        for n in [
            "Microsoft.WindowsStore", "Microsoft.StorePurchaseApp", "Microsoft.DesktopAppInstaller", "windows.immersivecontrolpanel",
            "Microsoft.Windows.ShellExperienceHost", "Microsoft.Windows.StartMenuExperienceHost", "MicrosoftWindows.Client.CBS", "MicrosoftWindows.Client.Core",
            "Microsoft.NET.Native.Runtime.2.2", "Microsoft.VCLibs.140.00", "Microsoft.UI.Xaml.2.8", "Microsoft.WindowsAppRuntime.1.5", "Microsoft.SecHealthUI",
            "Microsoft.AAD.BrokerPlugin", "Microsoft.AccountsControl", "Microsoft.LockApp", "Microsoft.XboxIdentityProvider", "Microsoft.Xbox.TCUI",
            "Microsoft.GamingServices", "Microsoft.WindowsTerminal", "Microsoft.WindowsCalculator", "Microsoft.Paint", "Microsoft.ScreenSketch",
            "Microsoft.Windows.Photos", "Microsoft.WindowsNotepad", "Microsoft.GetHelp", "Microsoft.HEVCVideoExtension", "Microsoft.MicrosoftEdge.Stable",
            "Microsoft.Windows.Search", "Microsoft.Win32WebViewHost", "Microsoft.CredDialogHost", "NVIDIACorp.NVIDIAControlPanel", "RealtekSemiconductorCorp.RealtekAudioControl",
        ] {
            assert!(app_of(n).is_none(), "{n}");
        }
    }

    #[test]
    fn names_are_matched_whole() {
        assert!(app_of("Microsoft.BingNews").is_some_and(|a| a.spare));
        assert!(app_of("microsoft.bingnews").is_some());
        assert!(app_of("Microsoft.BingNewsReader").is_none());
        assert!(app_of("king.com.CandyCrushSaga").is_some());
        assert!(app_of("D5EA27B7.Duolingo-LearnLanguagesforFree").is_some_and(|a| a.name == "Duolingo"));
        assert!(app_of("Microsoft.MSPaint").is_some() && app_of("Microsoft.Paint").is_none()); // Paint 3D goes, Paint stays
        assert!(app_of("ActiproSoftwareLLC.562882FEEB491").is_some_and(|a| a.name == "Code Writer"));
        assert!(app_of("NotDuolingo-LearnLanguagesforFree").is_none());
        assert!(app_of("Microsoft.Copilot").is_some_and(|a| a.name == "Copilot"));
        for (i, a) in APPS.iter().enumerate() {
            assert!(!a.name.is_empty() && !a.ru.is_empty() && !a.en.is_empty(), "{}", a.id);
            assert!(!APPS[..i].iter().any(|b| b.id.eq_ignore_ascii_case(a.id)), "{} twice", a.id);
        }
    }

    #[test]
    fn the_elevated_part_takes_only_the_list() {
        assert!(app_of_family("Microsoft.BingNews_8wekyb3d8bbwe").is_some());
        for f in ["Microsoft.WindowsStore_8wekyb3d8bbwe", "Microsoft.BingNews", "", "_", "Microsoft.BingNews_", r"Microsoft.BingNews_8wek\..", "king.com.a b_x"] {
            assert!(app_of_family(f).is_none(), "{f}");
        }
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(run_cli(&[]), 2);
        assert_eq!(run_cli(&args(&["Microsoft.WindowsStore_8wekyb3d8bbwe"])), 2);
    }

    #[test]
    fn nothing_is_picked_or_removable_until_the_user_picks() {
        let news = "Microsoft.BingNews_8wekyb3d8bbwe";
        let mut s = State { busy: false, found: Some(vec![found(news, "News", true), found("MSTeams_8wekyb3d8bbwe", "Microsoft Teams", false)]), picked: vec![] };
        let removes = |rows: &[Row]| rows.iter().filter(|r| matches!(r, Row::Item(_, _, Cmd::Bloat(Do::Remove | Do::RemoveAll)))).count();
        let rows = page(&s, &[], "");
        assert_eq!((removes(&rows), rows.iter().filter(|r| matches!(r, Row::Bloat { on: false, .. })).count()), (0, 2));
        s.picked.push(news.into());
        let rows = page(&s, &[], "");
        assert_eq!((removes(&rows), rows.iter().filter(|r| matches!(r, Row::Bloat { on: true, .. })).count()), (2, 1));
        // the search hides rows, never the count of what goes
        let rows = page(&s, &[], "teams");
        assert_eq!((removes(&rows), rows.iter().filter(|r| matches!(r, Row::Bloat { .. })).count()), (2, 1));
        s.busy = true;
        assert_eq!(removes(&page(&s, &[], "")), 0);
    }

    #[test]
    fn a_removed_app_has_a_way_back_until_it_is_here_again() {
        let news = "Microsoft.BingNews_8wekyb3d8bbwe";
        let removed = parse_removed("Microsoft.BingNews_8wekyb3d8bbwe;;nonsense;Microsoft.WindowsStore_8wekyb3d8bbwe");
        assert_eq!(removed, [news]);
        let back = |s: &State| page(s, &removed, "").iter().filter(|r| matches!(r, Row::Item(_, _, Cmd::Bloat(Do::Store(_))))).count();
        let mut s = State { busy: false, found: Some(vec![]), picked: vec![] };
        assert_eq!(back(&s), 1);
        s.found = Some(vec![found(news, "News", true)]);
        assert_eq!(back(&s), 0);
    }
}
