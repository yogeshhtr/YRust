//! "Ads, tracking and AI" on the Apps page: what Windows and its programs advertise, send or show unasked, one switch each.
//! A switch is on when every one of its values already says so, whoever wrote them. Before a value is written the old one is
//! saved, and switching off puts exactly that back. Nothing is switched on until the user does it.
//! Values of the user's own keys are written directly; policies (`admin`) go through one UAC prompt (`--quiet`, see `run_cli`).
//! Which values do what follows Win11Debloat (Raphire, MIT, see data/NOTICES.md); the texts and the code are our own. Left out on
//! purpose: anything that weakens protection (Defender, BitLocker, Find my device) and services.
use super::{Row, note, ping};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use yrust_common::reg;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Ads,
    Tracking,
    Ai,
    Other,
}

struct Switch {
    id: &'static str,
    kind: Kind,
    name: (&'static str, &'static str),
    what: (&'static str, &'static str),
    /// Nobody misses what it takes away: "Switch on the recommended ones" includes it.
    safe: bool,
    values: &'static [Value],
}

/// (key, value, DWORD)
type Value = (&'static str, &'static str, u32);

const CDM: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const ADVANCED: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const CLOUD: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent";
const AI: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI";
const EDGE: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Edge";
const CHROME: &str = r"HKLM\SOFTWARE\Policies\Google\Chrome";
const PAINT: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint";
const ONENOTE: &str = r"HKCU\Software\Microsoft\Office\16.0\OneNote\Options\Copilot";
const SESSION: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager";

const SWITCHES: &[Switch] = &[
    Switch {
        id: "start-ads", kind: Kind::Ads, safe: true,
        name: ("Без рекламы в меню «Пуск»", "No ads in Start"),
        what: ("Предложения приложений, сайтов и аккаунта", "App, website and account suggestions"),
        values: &[
            (CDM, "SubscribedContent-338388Enabled", 0), (CDM, "SystemPaneSuggestionsEnabled", 0),
            (ADVANCED, "Start_IrisRecommendations", 0), (ADVANCED, "Start_AccountNotifications", 0),
        ],
    },
    Switch {
        id: "tips", kind: Kind::Ads, safe: true,
        name: ("Без советов и предложений Windows", "No tips and offers from Windows"),
        what: ("Приветствие после обновлений, «завершите настройку», напоминания о копиях", "The welcome after updates, \"finish setting up\", backup reminders"),
        values: &[
            (CDM, "SubscribedContent-310093Enabled", 0), (CDM, "SubscribedContent-338389Enabled", 0), (CDM, "SoftLandingEnabled", 0),
            (r"HKCU\Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", "ScoobeSystemSettingEnabled", 0),
            (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\Windows.SystemToast.Suggested", "Enabled", 0),
            (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\Windows.SystemToast.BackupReminder", "Enabled", 0),
        ],
    },
    Switch {
        id: "settings-ads", kind: Kind::Ads, safe: true,
        name: ("Без рекламы в Параметрах Windows", "No ads in Windows Settings"),
        what: ("Предложения и уведомления об аккаунте", "Suggestions and account notifications"),
        values: &[
            (CDM, "SubscribedContent-338393Enabled", 0), (CDM, "SubscribedContent-353694Enabled", 0),
            (CDM, "SubscribedContent-353696Enabled", 0), (CDM, "SubscribedContent-353698Enabled", 0),
            (r"HKCU\Software\Microsoft\Windows\CurrentVersion\SystemSettings\AccountNotifications", "EnableAccountNotifications", 0),
        ],
    },
    Switch {
        id: "office-ads", kind: Kind::Ads, safe: true,
        name: ("Без рекламы Microsoft 365 и «Начало работы»", "No Microsoft 365 ads and \"Get started\""),
        what: ("Для всех пользователей", "For every user"),
        values: &[
            (CLOUD, "DisableConsumerAccountStateContent", 1), (CLOUD, "DisableCopilotPinScreen", 1), (CLOUD, "DisableGetStarted", 1),
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer", "HideRecommendedPersonalizedSites", 1),
        ],
    },
    Switch {
        id: "lock-ads", kind: Kind::Ads, safe: true,
        name: ("Без советов на экране блокировки", "No tips on the lock screen"),
        what: ("Факты и реклама поверх картинки", "Fun facts and ads over the picture"),
        values: &[(CDM, "SubscribedContent-338387Enabled", 0), (CDM, "RotatingLockScreenOverlayEnabled", 0)],
    },
    Switch {
        id: "explorer-ads", kind: Kind::Ads, safe: true,
        name: ("Без рекламы в Проводнике и «Поделиться»", "No ads in File Explorer and Share"),
        what: ("Предложения OneDrive и других приложений", "Offers of OneDrive and other apps"),
        values: &[(ADVANCED, "ShowSyncProviderNotifications", 0), (r"HKCU\Software\Microsoft\Windows\CurrentVersion\CDP", "EnablePromotionalAppsForShare", 0)],
    },
    Switch {
        id: "silent-apps", kind: Kind::Ads, safe: true,
        name: ("Без приложений, установленных без спроса", "No apps installed without asking"),
        what: ("Игры и пробные версии, которые Windows ставит сама", "Games and trials Windows adds by itself"),
        values: &[(CDM, "SilentInstalledAppsEnabled", 0), (CDM, "PreInstalledAppsEnabled", 0), (CDM, "OemPreInstalledAppsEnabled", 0)],
    },
    Switch {
        id: "phone-ads", kind: Kind::Ads, safe: true,
        name: ("Без предложений связать телефон", "No offers to link your phone"),
        what: ("Сама связь с телефоном не выключается", "Phone Link itself keeps working"),
        values: &[(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Mobility", "OptedIn", 0)],
    },
    Switch {
        id: "edge-ads", kind: Kind::Ads, safe: false,
        name: ("Edge без рекламы и новостей", "Edge without ads and news"),
        what: ("Покупки, баллы, лента; Edge покажет «управляется организацией»", "Shopping, rewards, the feed; Edge will say \"managed by your organization\""),
        values: &[
            (EDGE, "NewTabPageContentEnabled", 0), (EDGE, "NewTabPageHideDefaultTopSites", 1), (EDGE, "EdgeShoppingAssistantEnabled", 0),
            (EDGE, "ShowRecommendationsEnabled", 0), (EDGE, "WalletDonationEnabled", 0), (EDGE, "HideFirstRunExperience", 1),
            (EDGE, "ShowMicrosoftRewards", 0), (EDGE, "DefaultBrowserSettingsCampaignEnabled", 0),
            (EDGE, "SpotlightExperiencesAndRecommendationsEnabled", 0), (EDGE, "ShowAcrobatSubscriptionButton", 0),
            (EDGE, "AddressBarTrendingSuggestEnabled", 0), (EDGE, "ShowPDFDefaultRecommendationsEnabled", 0),
            (EDGE, "MicrosoftEdgeInsiderPromotionEnabled", 0), (EDGE, "UserFeedbackAllowed", 0),
        ],
    },
    Switch {
        id: "ad-id", kind: Kind::Tracking, safe: true,
        name: ("Без рекламного идентификатора", "No advertising ID"),
        what: ("Приложения не узнают вас по нему, реклама не подбирается по диагностике", "Apps cannot follow you with it, and diagnostic data picks no ads"),
        values: &[
            (r"HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", 0),
            (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Privacy", "TailoredExperiencesWithDiagnosticDataEnabled", 0),
        ],
    },
    Switch {
        id: "telemetry", kind: Kind::Tracking, safe: true,
        name: ("Меньше диагностики для Microsoft", "Less diagnostic data for Microsoft"),
        what: ("Только то, что Windows обязана отправлять; для всех пользователей", "Only what Windows insists on sending; for every user"),
        values: &[
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry", 0),
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection", "DoNotShowFeedbackNotifications", 1),
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AppCompat", "AITEnable", 0),
        ],
    },
    Switch {
        id: "typing", kind: Kind::Tracking, safe: true,
        name: ("Набор текста и рукописный ввод не изучаются", "Typing and handwriting are not studied"),
        what: ("Windows не собирает словарь из того, что вы пишете", "Windows builds no word list from what you write"),
        values: &[
            (r"HKCU\Software\Microsoft\Input\TIPC", "Enabled", 0),
            (r"HKCU\Software\Microsoft\InputPersonalization", "RestrictImplicitInkCollection", 1),
            (r"HKCU\Software\Microsoft\InputPersonalization", "RestrictImplicitTextCollection", 1),
            (r"HKCU\Software\Microsoft\InputPersonalization\TrainedDataStore", "HarvestContacts", 0),
            (r"HKCU\Software\Microsoft\Personalization\Settings", "AcceptedPrivacyPolicy", 0),
        ],
    },
    Switch {
        id: "activity", kind: Kind::Tracking, safe: true,
        name: ("Без истории действий", "No activity history"),
        what: ("Открытые файлы и сайты не записываются и не отправляются", "Files and sites you open are neither kept nor sent"),
        values: &[
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "PublishUserActivities", 0),
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "UploadUserActivities", 0),
        ],
    },
    Switch {
        id: "feedback", kind: Kind::Tracking, safe: true,
        name: ("Без запросов отзывов", "No requests for feedback"),
        what: ("Windows не спрашивает, нравится ли вам она", "Windows does not ask how you like it"),
        values: &[(r"HKCU\Software\Microsoft\Siuf\Rules", "NumberOfSIUFInPeriod", 0)],
    },
    Switch {
        id: "languages", kind: Kind::Tracking, safe: true,
        name: ("Сайты не видят список языков", "Websites cannot read your language list"),
        what: ("Языки, установленные в Windows", "The languages installed in Windows"),
        values: &[(r"HKCU\Control Panel\International\User Profile", "HttpAcceptLanguageOptOut", 1)],
    },
    Switch {
        id: "launches", kind: Kind::Tracking, safe: false,
        name: ("Запуски программ не запоминаются", "Programs you start are not counted"),
        what: ("Пропадёт список часто используемых в «Пуске» Windows", "Windows' Start loses its list of most used apps"),
        values: &[(ADVANCED, "Start_TrackProgs", 0)],
    },
    Switch {
        id: "speech", kind: Kind::Tracking, safe: false,
        name: ("Голос не отправляется в Microsoft", "Your voice is not sent to Microsoft"),
        what: ("Голосовой ввод (Win+H) может перестать работать", "Voice typing (Win+H) may stop working"),
        values: &[(r"HKCU\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy", "HasAccepted", 0)],
    },
    Switch {
        id: "web-search", kind: Kind::Tracking, safe: false,
        name: ("Поиск Windows без интернета", "Windows Search without the web"),
        what: ("Набранное не уходит в Bing", "What you type does not go to Bing"),
        values: &[(r"HKCU\Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", 1)],
    },
    Switch {
        id: "copilot", kind: Kind::Ai, safe: false,
        name: ("Без Copilot в Windows", "No Copilot in Windows"),
        what: ("Кнопка, подсказки и сам помощник; приложение удаляется отдельно", "The button, the hints and the assistant; the app is removed separately"),
        values: &[
            (ADVANCED, "ShowCopilotButton", 0), (ADVANCED, "ShowCopilotNudges", 0), (ADVANCED, "TaskbarCompanion", 0),
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot", "TurnOffWindowsCopilot", 1),
        ],
    },
    Switch {
        id: "recall", kind: Kind::Ai, safe: false,
        name: ("Без Recall и Click to Do", "No Recall and Click to Do"),
        what: ("Снимки экрана не сохраняются, а уже сделанные Windows удалит", "No pictures of your screen are kept; Windows deletes those it has"),
        values: &[(AI, "DisableAIDataAnalysis", 1), (AI, "TurnOffSavingSnapshots", 1), (AI, "DisableClickToDo", 1)],
    },
    Switch {
        id: "app-ai", kind: Kind::Ai, safe: false,
        name: ("Paint и Блокнот Windows без ИИ", "Windows' Paint and Notepad without AI"),
        what: ("Рисование по описанию, стирание, переписывание текста", "Pictures from words, generative erase, rewriting text"),
        values: &[
            (PAINT, "DisableCocreator", 1), (PAINT, "DisableGenerativeFill", 1), (PAINT, "DisableImageCreator", 1), (PAINT, "DisableGenerativeErase", 1),
            (r"HKLM\SOFTWARE\Policies\WindowsNotepad", "DisableAIFeatures", 1),
        ],
    },
    Switch {
        id: "office-ai", kind: Kind::Ai, safe: false,
        name: ("Office без Copilot", "Office without Copilot"),
        what: ("Word, Excel, PowerPoint и OneNote", "Word, Excel, PowerPoint and OneNote"),
        values: &[
            (r"HKCU\Software\Microsoft\Office\16.0\Word\Options", "EnableCopilot", 0),
            (r"HKCU\Software\Microsoft\Office\16.0\Excel\Options", "EnableCopilot", 0),
            (r"HKCU\Software\Microsoft\Office\16.0\PowerPoint\Options", "Enable Copilot in Settings", 0),
            (ONENOTE, "CopilotEnabled", 0), (ONENOTE, "CopilotNotebooksEnabled", 0), (ONENOTE, "CopilotSkittleEnabled", 0),
        ],
    },
    Switch {
        id: "edge-ai", kind: Kind::Ai, safe: false,
        name: ("Edge без ИИ", "Edge without AI"),
        what: ("Copilot и боковая панель; Edge покажет «управляется организацией»", "Copilot and the sidebar; Edge will say \"managed by your organization\""),
        values: &[
            (EDGE, "CopilotPageContext", 0), (EDGE, "CopilotCDPPageContext", 0), (EDGE, "HubsSidebarEnabled", 0),
            (EDGE, "Microsoft365CopilotChatIconEnabled", 0), (EDGE, "EdgeHistoryAISearchEnabled", 0), (EDGE, "ComposeInlineEnabled", 0),
            (EDGE, "GenAILocalFoundationalModelSettings", 1), (EDGE, "NewTabPageBingChatEnabled", 0), (EDGE, "BuiltInAIAPIsEnabled", 0),
            (EDGE, "AIGenThemesEnabled", 0), (EDGE, "CopilotAddressBarSuggestionsEnabled", 0), (EDGE, "CopilotNewTabPageEnabled", 0),
        ],
    },
    Switch {
        id: "chrome-ai", kind: Kind::Ai, safe: false,
        name: ("Chrome без ИИ", "Chrome without AI"),
        what: ("Gemini и загрузка моделей; Chrome покажет «управляется организацией»", "Gemini and model downloads; Chrome will say \"managed by your organization\""),
        values: &[
            (CHROME, "AIModeSettings", 1), (CHROME, "GeminiSettings", 1), (CHROME, "GenAILocalFoundationalModelSettings", 1),
            (CHROME, "HelpMeWriteSettings", 2), (CHROME, "HistorySearchSettings", 2), (CHROME, "TabCompareSettings", 2),
            (CHROME, "CreateThemesSettings", 2), (CHROME, "DevToolsGenAiSettings", 2),
        ],
    },
    Switch {
        id: "edge-idle", kind: Kind::Other, safe: true,
        name: ("Edge не работает, пока закрыт", "Edge does not run while it is closed"),
        what: ("Не подгружается при входе и освобождает память", "It is not preloaded at sign-in and gives its memory back"),
        values: &[(EDGE, "StartupBoostEnabled", 0), (EDGE, "BackgroundModeEnabled", 0)],
    },
    Switch {
        id: "game-dvr", kind: Kind::Other, safe: false,
        name: ("Без фоновой записи игр", "No game recording in the background"),
        what: ("Запись Game Bar (Win+G) перестанет работать", "Recording with Game Bar (Win+G) stops working"),
        values: &[
            (r"HKCU\System\GameConfigStore", "GameDVR_Enabled", 0),
            (r"HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", 0),
        ],
    },
    Switch {
        id: "maker-apps", kind: Kind::Other, safe: false,
        name: ("Изготовитель ПК не ставит программы сам", "The PC's maker cannot put its programs back"),
        what: ("Из прошивки и вместе с устройствами; после перезагрузки", "From the firmware and along with devices; after a restart"),
        values: &[
            (SESSION, "DisableWpbtExecution", 1),
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Device Metadata", "PreventDeviceMetadataFromNetwork", 1),
        ],
    },
    Switch {
        id: "no-restart", kind: Kind::Other, safe: false,
        name: ("Без перезагрузки, пока вы в системе", "No restart while you are signed in"),
        what: ("Обновления ждут, пока вы перезагрузите сами: не откладывайте надолго", "Updates wait until you restart yourself: do not put it off for long"),
        values: &[
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU", "NoAutoRebootWithLoggedOnUsers", 1),
            (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU", "AUOptions", 4),
        ],
    },
];

/// What a row of the page does.
#[derive(Clone)]
pub enum Do {
    Open,
    Close,
    Flip(&'static str),
    /// Every switch nobody misses anything from.
    Recommended,
    /// Puts back everything that was switched on here.
    Back,
}

static OPEN: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

/// Old values of the user's own keys, and of the policies (writable by administrators only); names are "key|value".
const SAVED: &str = r"HKCU\Software\YRust\Settings\Quiet";
const SAVED_ADMIN: &str = r"HKLM\SOFTWARE\YRust\Quiet";

pub fn is_open() -> bool {
    OPEN.load(Relaxed)
}

pub fn close() {
    OPEN.store(false, Relaxed);
}

fn by_id(id: &str) -> Option<&'static Switch> {
    SWITCHES.iter().find(|s| s.id == id)
}

/// Only an administrator may write here; `Software\Policies` of a user is closed to that user too.
fn admin(key: &str) -> bool {
    key.starts_with(r"HKLM\") || key.starts_with(r"HKCU\Software\Policies\")
}

fn is_on(s: &Switch) -> bool {
    s.values.iter().all(|(key, name, data)| reg::get_dword(key, name) == Some(*data))
}

/// What was in a value before: "none" or its number. None: the record says neither.
fn parse_saved(s: &str) -> Option<Option<u32>> {
    if s == "none" { Some(None) } else { s.parse().ok().map(Some) }
}

/// Writes one value, or puts the old one back. `key` is where it is written, `store` where old values are kept.
fn write(store: &str, key: &str, (name, data): (&str, u32), on: bool) -> bool {
    let record = format!("{key}|{name}");
    let saved = reg::get_text(store, &record);
    if on {
        let now = reg::get_dword(key, name);
        if now == Some(data) {
            return true;
        }
        if now.is_none() && reg::exists(key, Some(name)) {
            return false; // a value of another type: not ours to overwrite
        }
        // an older record stays: it is what the user had before YRust
        let kept = saved.is_some() || reg::set_text(store, &record, &now.map_or("none".into(), |v| v.to_string()));
        return kept && reg::set_dword(key, name, data);
    }
    if reg::get_dword(key, name) != Some(data) {
        return reg::delete_value(store, &record); // changed since, by someone else: theirs stays
    }
    let ok = match saved.as_deref().and_then(parse_saved).flatten() {
        Some(old) if old != data => reg::set_dword(key, name, old),
        _ => reg::delete_value(key, name), // Windows' own default
    };
    ok && reg::delete_value(store, &record)
}

/// The switches with an old value kept: what was switched on here, not by another program.
fn ours() -> Vec<&'static str> {
    let sid = yrust_common::accounts::own_sid().unwrap_or_default();
    let kept = |(key, name, _): &Value| {
        let (store, key) = if admin(key) { (SAVED_ADMIN, reg::for_user(key, &sid)) } else { (SAVED, key.to_string()) };
        reg::exists(store, Some(&format!("{key}|{name}")))
    };
    SWITCHES.iter().filter(|s| s.values.iter().any(kept)).map(|s| s.id).collect()
}

/// The values of `s` that need an administrator, or the others; false when one of them failed.
fn apply(s: &Switch, on: bool, elevated: bool, sid: &str) -> bool {
    let store = if elevated { SAVED_ADMIN } else { SAVED };
    // every value is tried, also after one that failed
    s.values.iter().filter(|(key, ..)| admin(key) == elevated).fold(true, |ok, (key, name, data)| {
        let key = if elevated { reg::for_user(key, sid) } else { key.to_string() };
        write(store, &key, (name, *data), on) && ok
    })
}

/// (on, the user's SID, the switches) of the elevated part's arguments; None unless all of them are what `set` sends.
fn parse_args(args: &[String]) -> Option<(bool, &str, Vec<&'static Switch>)> {
    let [verb, sid, ids @ ..] = args else { return None };
    let on = match verb.as_str() {
        "on" => true,
        "off" => false,
        _ => return None,
    };
    let list: Vec<_> = ids.iter().map(|id| by_id(id)).collect::<Option<_>>()?;
    (yrust_common::accounts::is_person(sid) && !list.is_empty()).then_some((on, sid.as_str(), list))
}

/// `rust-settings --quiet on|off <sid> <switch>...`, started elevated by `set`. Writes only the values of `SWITCHES`.
pub fn run_cli(args: &[String]) -> i32 {
    let Some((on, sid, list)) = parse_args(args) else { return 2 };
    i32::from(!list.into_iter().fold(true, |ok, s| apply(s, on, true, sid) && ok))
}

/// Switches `ids` on or off on a thread of its own, one job at a time, and says how it went.
fn set(ids: Vec<&'static str>, on: bool) {
    if ids.is_empty() || BUSY.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let list: Vec<&Switch> = ids.iter().filter_map(|id| by_id(id)).collect();
        let policies: Vec<&&Switch> = list.iter().filter(|s| s.values.iter().any(|(key, ..)| admin(key))).collect();
        let mut cancelled = false;
        if !policies.is_empty() {
            // first, so that a refused prompt changes nothing at all
            let verb = if on { "on" } else { "off" };
            let args: Option<Vec<String>> = yrust_common::accounts::own_sid().map(|sid| {
                ["--quiet".to_string(), verb.to_string(), sid].into_iter().chain(policies.iter().map(|s| s.id.to_string())).collect()
            });
            cancelled = args.and_then(super::security::elevate).is_none();
        }
        if !cancelled {
            for s in &list {
                apply(s, on, false, "");
            }
        }
        // what the values say now counts, not what the calls said
        let left: Vec<&str> = list.iter().filter(|s| is_on(s) != on).map(|s| t!(s.name.0, s.name.1)).collect();
        BUSY.store(false, Relaxed);
        note(if cancelled {
            t!("Отменено", "Cancelled").into()
        } else if !left.is_empty() {
            tf!("Windows не разрешила: {}", "Windows did not allow: {}", left.join(", "))
        } else {
            t!("Готово. Часть изменений видна после повторного входа", "Done. Some of it shows after you sign in again").into()
        });
        ping();
    });
}

pub fn run(what: Do) {
    match what {
        Do::Open => OPEN.store(true, Relaxed),
        Do::Close => close(),
        Do::Flip(id) => {
            if let Some(s) = by_id(id) {
                set(vec![id], !is_on(s));
            }
        }
        Do::Recommended => set(SWITCHES.iter().filter(|s| s.safe && !is_on(s)).map(|s| s.id).collect(), true),
        Do::Back => set(ours(), false),
    }
}

/// The entry on the Apps page and on the list of preinstalled apps.
pub fn entry() -> Row {
    let on = SWITCHES.iter().filter(|s| is_on(s)).count();
    let value = tf!("включено: {} из {}", "{} of {} switched on", on, SWITCHES.len());
    Row::Item(t!("Реклама, слежка и ИИ", "Ads, tracking and AI").into(), value, super::Cmd::Quiet(Do::Open))
}

pub fn rows(query: &str) -> Vec<Row> {
    page(&SWITCHES.iter().map(is_on).collect::<Vec<_>>(), !ours().is_empty(), BUSY.load(Relaxed), query)
}

/// `on`: the state of each of `SWITCHES`; `undo`: something can be put back.
fn page(on: &[bool], undo: bool, busy: bool, query: &str) -> Vec<Row> {
    let item = |label: &str, value: String, what: Do| Row::Item(label.into(), value, super::Cmd::Quiet(what));
    let mut rows = vec![item(t!("Назад", "Back"), String::new(), Do::Close)];
    if busy {
        rows.push(Row::Info(t!("Подождите", "Please wait").into(), t!("работаю…", "working…").into()));
    } else {
        let todo = SWITCHES.iter().zip(on).filter(|(s, on)| s.safe && !**on).count();
        if todo > 0 {
            rows.push(item(t!("Включить рекомендованные", "Switch on the recommended ones"), todo.to_string(), Do::Recommended));
        }
        if undo {
            rows.push(item(t!("Вернуть всё как было", "Put everything back"), String::new(), Do::Back));
        }
    }
    let titles = [
        (Kind::Ads, t!("Реклама", "Ads")),
        (Kind::Tracking, t!("Слежка", "Tracking")),
        (Kind::Ai, t!("Искусственный интеллект", "AI")),
        (Kind::Other, t!("Прочее", "Other")),
    ];
    for (kind, title) in titles {
        let group: Vec<Row> = SWITCHES.iter().zip(on).filter(|(s, _)| s.kind == kind).filter_map(|(s, on)| {
            let (name, what) = (t!(s.name.0, s.name.1), t!(s.what.0, s.what.1));
            let hit = query.is_empty() || name.to_lowercase().contains(query) || what.to_lowercase().contains(query);
            hit.then(|| Row::Quiet { id: s.id, name: name.into(), what, on: *on })
        }).collect();
        if !group.is_empty() {
            rows.push(Row::Header(title.into()));
            rows.extend(group);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cmd;

    #[test]
    fn the_list_is_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for (i, s) in SWITCHES.iter().enumerate() {
            assert!(!SWITCHES[..i].iter().any(|b| b.id == s.id), "{} twice", s.id);
            assert!(!s.values.is_empty() && s.id.bytes().all(|c| c.is_ascii_lowercase() || c == b'-'), "{}", s.id);
            for (key, name, _) in s.values {
                assert!(key.starts_with(r"HKCU\") || key.starts_with(r"HKLM\"), "{key}");
                assert!(!name.contains('|') && !key.contains('|') && !key.ends_with('\\'), "{key} {name}");
                // two switches on one value would undo each other
                assert!(seen.insert(format!("{key}|{name}").to_lowercase()), "{key} {name} twice");
            }
        }
    }

    #[test]
    fn protection_is_never_switched_off() {
        for s in SWITCHES {
            for (key, name, _) in s.values {
                let all = format!("{key} {name}").to_lowercase();
                for bad in ["defender", "smartscreen", "bitlocker", "firewall", r"\services\", "deviceguard", "findmydevice", "noautoupdate"] {
                    assert!(!all.contains(bad), "{all}");
                }
            }
        }
    }

    #[test]
    fn policies_need_an_administrator_and_own_keys_do_not() {
        assert!(admin(EDGE) && admin(SESSION) && admin(r"HKCU\Software\Policies\Microsoft\Windows\Explorer"));
        assert!(!admin(CDM) && !admin(ADVANCED));
    }

    #[test]
    fn the_elevated_part_takes_only_the_list() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let me = "S-1-5-21-1-2-3-1001";
        assert!(parse_args(&args(&["on", me, "telemetry", "recall"])).is_some_and(|(on, _, l)| on && l.len() == 2));
        assert!(parse_args(&args(&["off", me, "telemetry"])).is_some_and(|(on, ..)| !on));
        for bad in [&[][..], &["on"], &["on", me], &["on", me, "nonsense"], &["on", me, "telemetry", ""], &["maybe", me, "telemetry"], &["on", "S-1-5-18", "telemetry"], &["on", r"S-1-5-21-1\x", "telemetry"]] {
            assert!(parse_args(&args(bad)).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn the_old_value_comes_back() {
        assert_eq!((parse_saved("none"), parse_saved("0"), parse_saved("4")), (Some(None), Some(Some(0)), Some(Some(4))));
        assert_eq!((parse_saved(""), parse_saved("-1")), (None, None));
        let (key, store) = (format!(r"HKCU\Software\YRust\Test\Quiet{}", std::process::id()), format!(r"HKCU\Software\YRust\Test\Saved{}", std::process::id()));
        // had a value of its own
        assert!(reg::set_dword(&key, "A", 7) && write(&store, &key, ("A", 0), true));
        assert_eq!(reg::get_dword(&key, "A"), Some(0));
        assert!(write(&store, &key, ("A", 0), true)); // twice: still the first one is kept
        assert!(write(&store, &key, ("A", 0), false));
        assert_eq!(reg::get_dword(&key, "A"), Some(7));
        // had none
        assert!(write(&store, &key, ("B", 1), true) && write(&store, &key, ("B", 1), false));
        assert!(!reg::exists(&key, Some("B")));
        // text is somebody else's
        assert!(reg::set_text(&key, "C", "x") && !write(&store, &key, ("C", 1), true));
        assert_eq!(reg::get_text(&key, "C").as_deref(), Some("x"));
        // changed by someone after us: theirs stays
        assert!(write(&store, &key, ("D", 1), true) && reg::set_dword(&key, "D", 5) && write(&store, &key, ("D", 1), false));
        assert_eq!(reg::get_dword(&key, "D"), Some(5));
        assert!(reg::values(&store).is_empty());
        for n in ["A", "C", "D"] {
            reg::delete_value(&key, n);
        }
    }

    #[test]
    fn nothing_is_on_by_itself_and_everything_can_go_back() {
        let has = |rows: &[Row], f: fn(&Do) -> bool| rows.iter().any(|r| matches!(r, Row::Item(_, _, Cmd::Quiet(d)) if f(d)));
        let mut on = vec![false; SWITCHES.len()];
        let rows = page(&on, false, false, "");
        assert_eq!(rows.iter().filter(|r| matches!(r, Row::Quiet { on: false, .. })).count(), SWITCHES.len());
        assert!(has(&rows, |d| matches!(d, Do::Recommended)) && !has(&rows, |d| matches!(d, Do::Back)));
        on.fill(true);
        let rows = page(&on, true, false, "");
        assert!(!has(&rows, |d| matches!(d, Do::Recommended)) && has(&rows, |d| matches!(d, Do::Back)));
        assert!(!has(&page(&on, true, true, ""), |d| matches!(d, Do::Back)));
        assert_eq!(page(&on, true, false, "copilot").iter().filter(|r| matches!(r, Row::Quiet { .. })).count(), 3);
    }
}
