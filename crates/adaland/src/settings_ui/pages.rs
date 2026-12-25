//! Text and rows of every section. One row changes one key of the settings file.

use adaland_core::config::*;
use adaland_core::config_edit::Setting;
use adaland_core::form::{Button, Command, Control, Item, Look, Row};
use adaland_core::hotkey::parse_hotkey;
use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MapVirtualKeyW};

use crate::draw::icon;
use crate::launch;
use crate::settings;
use crate::strings::t;

/// Glyph and name, top to bottom.
pub fn sections() -> [(&'static str, &'static str); 7] {
    [
        (icon::SETTINGS, t("General", "Genel")),
        (icon::LOOK, t("Look", "Görünüm")),
        (icon::BELL, t("Notifications", "Bildirimler")),
        (icon::APPS, t("Quick launch", "Hızlı başlatma")),
        (icon::CARDS, t("Clipboard and shelf", "Pano ve raf")),
        (icon::HEADPHONE, t("Devices", "Cihazlar")),
        (icon::INFO, t("About", "Hakkında")),
    ]
}

pub const QUICK_LAUNCH: usize = 3;
pub const CLIPBOARD: usize = 4;

/// What the page knows beyond the settings file.
#[derive(Default)]
pub struct Extra {
    pub monitors: usize,
    /// The next keys become the shortcut of this setting.
    pub recording: Option<&'static str>,
    /// Modifiers that are down during a recording, as "Ctrl+Alt+".
    pub held: String,
    /// Why the last keys are no shortcut.
    pub hint: &'static str,
    /// Setting, and the shortcut that belongs to another app.
    pub busy_keys: Option<(&'static str, String)>,
    /// "Delete all" waits for a yes.
    pub asking: bool,
    pub erased: bool,
}

const COLORS: [[u8; 3]; 6] = [
    [0x4C, 0xC2, 0xFF],
    [0x6C, 0xCB, 0x5F],
    [0xF7, 0xB9, 0x55],
    [0xFF, 0x8A, 0x65],
    [0xF4, 0x8F, 0xB1],
    [0xB3, 0x9D, 0xDB],
];

fn row(key: &'static str, title: &str, note: &str, control: Control) -> Row {
    Row { key, title: title.into(), note: note.into(), alert: false, icon: None, control }
}

fn switch(key: &'static str, title: &str, note: &str, on: bool) -> Item {
    Item::Row(row(key, title, note, Control::Switch(on)))
}

/// `options`: shown word, word in the file, value.
fn choice<T: PartialEq>(key: &'static str, title: &str, note: &str, now: T, options: Vec<(&str, &str, T)>) -> Row {
    let selected = options.iter().position(|o| o.2 == now);
    let options = options.into_iter().map(|o| (o.0.to_string(), Setting::Text(o.1.into()))).collect();
    row(key, title, note, Control::Choice { look: Look::Words, options, selected })
}

fn slider(key: &'static str, title: &str, note: &str, value: u32, range: (u32, u32, u32), unit: &'static str) -> Item {
    let (min, max, step) = range;
    Item::Row(row(key, title, note, Control::Slider { value, min, max, step, unit }))
}

fn button(label: &str, command: Command) -> Button {
    Button { label: label.into(), command, danger: false }
}

fn buttons(title: &str, note: &str, all: Vec<Button>) -> Row {
    row("", title, note, Control::Buttons(all))
}

pub fn items(section: usize, cfg: &Config, extra: &Extra) -> Vec<Item> {
    match section {
        0 => general(cfg, extra),
        1 => look(cfg, extra),
        2 => notifications(cfg),
        QUICK_LAUNCH => quick_launch(cfg),
        CLIPBOARD => clipboard_and_shelf(cfg, extra),
        5 => devices(cfg),
        _ => about(),
    }
}

/// "Alt+H" with spaces, as people read it.
pub fn spaced(keys: &str) -> String {
    keys.split('+').map(|key| on_keyboard(key.trim())).collect::<Vec<_>>().join(" + ")
}

/// An `Oem` key has its character of the active keyboard layout.
fn on_keyboard(name: &str) -> String {
    if !name.to_lowercase().starts_with("oem") {
        return name.to_string();
    }
    let code = parse_hotkey(&format!("Ctrl+{name}")).map_or(0, |h| h.key);
    // The highest bit marks a dead key.
    let sign = unsafe { MapVirtualKeyW(code as u32, MAPVK_VK_TO_CHAR) } & 0x7FFF_FFFF;
    char::from_u32(sign).filter(|c| !c.is_control()).map_or(name.to_string(), |c| c.to_uppercase().collect())
}

/// Row of a shortcut.
fn keys(key: &'static str, title: &str, note: &str, now: &str, extra: &Extra) -> Item {
    let recording = extra.recording == Some(key);
    let busy = extra.busy_keys.as_ref().filter(|b| b.0 == key).map(|b| &b.1);
    let text = match (busy, recording) {
        (_, true) if !extra.held.is_empty() => spaced(&extra.held) + "…",
        (_, true) => t("Press the keys…", "Tuşlara bas…").to_string(),
        (Some(keys), _) => spaced(keys),
        _ if now.is_empty() => t("Off", "Kapalı").to_string(),
        _ => spaced(now),
    };
    let note = match (busy, recording) {
        (_, true) if !extra.hint.is_empty() => extra.hint,
        (_, true) => t("Esc goes back, Delete turns it off", "Esc vazgeçer, Delete kapatır"),
        (Some(_), _) => t("Another app already uses this shortcut", "Bu kısayolu başka bir uygulama kullanıyor"),
        _ => note,
    };
    let alert = busy.is_some() && !recording;
    Item::Row(Row { alert, ..row(key, title, note, Control::Keys { text, recording }) })
}

fn general(cfg: &Config, extra: &Extra) -> Vec<Item> {
    let toggle = t("Show or hide the island", "Adayı göster veya gizle");
    let hint = t("Press the button and then the keys", "Değiştirmek için düğmeye, sonra tuşlara bas");
    let mic = t("Mute the microphone", "Mikrofonu sessize al");
    let mic_hint = t("For all programs. The button is on the tools tab", "Bütün programlar için. Düğmesi Araçlar sekmesinde");
    let expand = choice("expand", t("What opens the island", "Adayı açan hareket"), "", cfg.expand, vec![
        (t("Hover", "Üstüne gelme"), "hover", ExpandOn::Hover),
        (t("Click", "Tıklama"), "click", ExpandOn::Click),
        (t("Double click", "Çift tıklama"), "double-click", ExpandOn::DoubleClick),
    ]);
    let delay = (0, 2000, 20);
    let long = t("Every fourth break is three times as long", "Her dördüncü mola üç kat uzundur");
    let full = t("The island stays away from games and videos", "Oyun ve video sırasında ada görünmez");
    vec![
        switch("autostart", t("Start with Windows", "Windows ile başla"), "", cfg.autostart),
        keys("hotkey", toggle, hint, &cfg.hotkey, extra),
        keys("mic_hotkey", mic, mic_hint, &cfg.mic_hotkey, extra),
        Item::Row(expand),
        slider("open_delay_ms", t("Delay before it opens", "Açılma gecikmesi"), "", cfg.open_delay_ms, delay, "ms"),
        slider("close_delay_ms", t("Delay before it closes", "Kapanma gecikmesi"), "", cfg.close_delay_ms, delay, "ms"),
        switch("hide_in_fullscreen", t("Hide in full screen", "Tam ekranda gizle"), full, cfg.hide_in_fullscreen),
        slider("timer_minutes", t("Timer", "Sayaç süresi"), "", cfg.timer_minutes, (1, 180, 1), t("min", "dk")),
        slider("pomodoro_minutes", t("Pomodoro: work", "Pomodoro: çalışma"), "", cfg.pomodoro_minutes, (5, 90, 5), t("min", "dk")),
        slider("pomodoro_break_minutes", t("Pomodoro: break", "Pomodoro: mola"), long, cfg.pomodoro_break_minutes, (1, 30, 1), t("min", "dk")),
        switch("timer_sound", t("Sound at the end of the timer", "Sayaç bitince ses çal"), "", cfg.timer_sound),
    ]
}

fn look(cfg: &Config, extra: &Extra) -> Vec<Item> {
    let mut mode = choice("mode", t("Style", "Biçim"), "", cfg.mode, vec![
        (t("Thin line", "İnce çizgi"), "thin-line", Mode::ThinLine),
        (t("Floating", "Yüzen"), "floating", Mode::Floating),
        (t("Notch", "Çentik"), "notch", Mode::Notch),
    ]);
    if let Control::Choice { look, .. } = &mut mode.control {
        *look = Look::Modes;
    }
    let position = choice("position", t("Screen edge", "Ekran kenarı"), "", cfg.position, vec![
        (t("Top", "Üst"), "top", Position::Top),
        (t("Bottom", "Alt"), "bottom", Position::Bottom),
        (t("Left", "Sol"), "left", Position::Left),
        (t("Right", "Sağ"), "right", Position::Right),
    ]);
    let note = if extra.monitors > 1 { t("Numbers go from left to right", "Numaralar soldan sağa") } else { "" };
    let mut monitor = choice("monitor", t("Monitor", "Ekran"), note, cfg.monitor, vec![
        (t("Main", "Birincil"), "primary", MonitorChoice::Primary),
        (t("Where I work", "Çalıştığım"), "pointer", MonitorChoice::Pointer),
    ]);
    if let Control::Choice { options, selected, .. } = &mut monitor.control
        && (extra.monitors > 1 || cfg.monitor == MonitorChoice::All)
    {
        if cfg.monitor == MonitorChoice::All {
            *selected = Some(options.len());
        }
        options.push((t("All", "Tümü").to_string(), Setting::Text("all".into())));
        for n in 1..=extra.monitors.min(9) as u32 {
            if cfg.monitor == MonitorChoice::Number(n as u8) {
                *selected = Some(options.len());
            }
            options.push((n.to_string(), Setting::Int(n)));
        }
    }
    let theme = choice("theme", t("Theme", "Tema"), "", cfg.theme, vec![
        ("Windows", "system", Theme::System),
        (t("Dark", "Koyu"), "dark", Theme::Dark),
        (t("Light", "Açık"), "light", Theme::Light),
    ]);
    let animation = choice("animation", t("Animation", "Animasyon"), "", cfg.animation, vec![
        (t("Smooth", "Yumuşak"), "smooth", Animation::Smooth),
        (t("Lively", "Canlı"), "lively", Animation::Lively),
        (t("Off", "Kapalı"), "off", Animation::Off),
    ]);
    let zone = t("Raise it when the island is hard to open", "Ada zor açılıyorsa artır");
    vec![
        Item::Row(mode),
        Item::Row(position),
        Item::Row(monitor),
        Item::Row(theme),
        Item::Row(accent(cfg)),
        Item::Row(animation),
        slider("thin_line_height", t("Line height", "Çizgi kalınlığı"), "", cfg.thin_line_height, (2, 12, 1), "px"),
        slider("hot_zone_height", t("Mouse zone", "Fareyi algılayan alan"), zone, cfg.hot_zone_height, (2, 12, 1), "px"),
    ]
}

fn hex([r, g, b]: [u8; 3]) -> Setting {
    Setting::Text(format!("#{r:02X}{g:02X}{b:02X}"))
}

fn accent(cfg: &Config) -> Row {
    let mut options = vec![("Windows".to_string(), Setting::Text("system".into()))];
    options.extend(COLORS.map(|c| (String::new(), hex(c))));
    let selected = match cfg.accent {
        None => Some(0),
        Some(c) => COLORS.iter().position(|&k| k == c).map(|i| i + 1),
    };
    let note = if selected.is_none() { t("A colour from the settings file", "Ayar dosyasındaki bir renk") } else { "" };
    row("accent", t("Accent colour", "Vurgu rengi"), note, Control::Choice { look: Look::Colors, options, selected })
}

/// `None` for the option that is a word.
pub fn color_of(setting: &Setting) -> Option<[u8; 3]> {
    COLORS.into_iter().find(|&c| *setting == hex(c))
}

fn notifications(cfg: &Config) -> Vec<Item> {
    let hint = t("Choose \"Always\" if your volume keys do not show it", "Ses tuşun adayı göstermiyorsa \"Her zaman\" seç");
    let volume = choice("volume_flash", t("Volume", "Ses düzeyi"), hint, cfg.volume_flash, vec![
        (t("With keys", "Tuşla"), "keys", VolumeFlash::Keys),
        (t("Always", "Her zaman"), "always", VolumeFlash::Always),
        (t("Off", "Kapalı"), "off", VolumeFlash::Off),
    ]);
    let mute = t("For browsers and the last player", "Tarayıcılar ve son bildiren oynatıcı için");
    let replace = t("Replace the volume display of Windows", "Windows ses göstergesinin yerine geç");
    let external = t("Messages from your scripts", "Betiklerinden gelen iletiler");
    let external_note = t(
        "adaland.exe --notify \"text\". Every program you run can send one",
        "adaland.exe --notify \"metin\". Çalıştırdığın her program gönderebilir",
    );
    vec![
        switch("media_flash", t("New track", "Yeni parça"), "", cfg.media_flash),
        switch("mute_repeat_sources", t("Mute a repeated source", "Aynı kaynağı sustur"), mute, cfg.mute_repeat_sources),
        Item::Row(volume),
        switch("replace_volume_osd", replace, "", cfg.replace_volume_osd),
        switch("power_flash", t("Battery and charging", "Pil ve şarj"), "", cfg.power_flash),
        switch("brightness_flash", t("Screen brightness", "Ekran parlaklığı"), "", cfg.brightness_flash),
        switch("external_messages", external, external_note, cfg.external_messages),
    ]
}

fn quick_launch(cfg: &Config) -> Vec<Item> {
    let place = |i| {
        let mut row = match cfg.quick_launch.get(i) {
            Some(target) => {
                let change = button(t("Change", "Değiştir"), Command::PickProgram(i));
                let remove = button(t("Remove", "Kaldır"), Command::RemoveProgram(i));
                buttons(&launch::full_name(target), target, vec![change, remove])
            }
            None => {
                let pick = button(t("Choose a program", "Program seç"), Command::PickProgram(i));
                buttons(t("Free place", "Boş yuva"), "", vec![pick])
            }
        };
        row.icon = Some(i);
        Item::Row(row)
    };
    let mut all: Vec<Item> = (0..MAX_QUICK_LAUNCH).map(place).collect();
    let links = t("For a web address, use the settings file.", "Web adresi eklemek için ayar dosyasını kullan.");
    all.push(Item::Paragraph(links.into()));
    all
}

fn clipboard_and_shelf(cfg: &Config, extra: &Extra) -> Vec<Item> {
    let times = |forever: bool| {
        let mut all = vec![
            (t("1 hour", "1 saat"), "1h", Keep::Hour),
            (t("24 hours", "24 saat"), "24h", Keep::Day),
            (t("7 days", "7 gün"), "7d", Keep::Week),
            (t("30 days", "30 gün"), "30d", Keep::Month),
        ];
        all.extend(forever.then_some((t("No end", "Süresiz"), "forever", Keep::Forever)));
        all
    };
    let storage = |key, now| {
        choice(key, t("When Adaland ends", "Ada kapanınca"), "", now, vec![
            (t("Keep", "Sakla"), "encrypted", Storage::Encrypted),
            (t("Forget", "Unut"), "memory", Storage::Memory),
        ])
    };
    let keep = t("Keep for", "Saklama süresi");
    let pinned = t("Pinned cards stay", "Sabitlenenler silinmez");
    let kinds = t("Text, links and pictures", "Metin, bağlantı ve resim");
    let most = t("Most records", "En çok kayıt");
    let mut all = vec![
        Item::Heading(t("Clipboard", "Pano").into()),
        switch("clipboard", t("Keep a clipboard history", "Pano geçmişini tut"), kinds, cfg.clipboard),
        Item::Row(choice("clipboard_keep", keep, pinned, cfg.clipboard_keep, times(false))),
        slider("clipboard_max_items", most, "", cfg.clipboard_max_items, (10, 500, 10), ""),
        Item::Row(storage("clipboard_storage", cfg.clipboard_storage)),
        Item::Row(buttons(
            t("Programs that are never stored", "Kaydedilmeyen programlar"),
            t("Copies with a password mark are skipped anyway", "Parola işareti taşıyan kopyalar zaten atlanır"),
            vec![button(t("Add", "Ekle"), Command::AddExcluded)],
        )),
    ];
    for (i, program) in cfg.clipboard_exclude.iter().enumerate() {
        let remove = button(t("Remove", "Kaldır"), Command::RemoveExcluded(i));
        all.push(Item::Row(buttons(program, "", vec![remove])));
    }
    let downloads = t("Add finished downloads", "Biten indirmeleri ekle");
    let downloads_note = t("From the Downloads folder. No file is opened", "İndirilenler klasöründen. Hiçbir dosya açılmaz");
    let path = t("Keeps the place of a file, not the file", "Dosyanın kendisini değil, yerini tutar");
    let privacy = t(
        "Records are encrypted on the disk. Your Windows account protects the key. Somebody who gets the disk, or \
         another account on this PC, cannot read them. A harmful program in your own account can.",
        "Kayıtlar diskte şifrelidir. Anahtarı Windows hesabın korur. Diskini ele geçiren biri veya bu bilgisayardaki \
         başka bir hesap kayıtları okuyamaz. Senin hesabında çalışan zararlı bir program okuyabilir.",
    );
    all.extend([
        Item::Heading(t("Shelf", "Raf").into()),
        switch("shelf", t("Drop shelf", "Bırakma rafı"), path, cfg.shelf),
        Item::Row(choice("shelf_keep", keep, pinned, cfg.shelf_keep, times(true))),
        Item::Row(storage("shelf_storage", cfg.shelf_storage)),
        switch("shelf_downloads", downloads, downloads_note, cfg.shelf_downloads),
        Item::Heading(t("Privacy", "Gizlilik").into()),
        Item::Paragraph(privacy.into()),
        Item::Row(erase(extra)),
    ]);
    all
}

fn erase(extra: &Extra) -> Row {
    let danger = |label, command| Button { danger: true, ..button(label, command) };
    if extra.asking {
        let cancel = button(t("Cancel", "Vazgeç"), Command::KeepRecords);
        return buttons(
            t("Delete everything?", "Tümü silinsin mi?"),
            t("This cannot be undone. Your files stay.", "Geri alınamaz. Dosyalarına dokunulmaz."),
            vec![cancel, danger(t("Delete", "Sil"), Command::Erase)],
        );
    }
    let note = match extra.erased {
        true => t("Everything is deleted", "Hepsi silindi"),
        false => t("Also the pinned cards and the key", "Sabitlenenler ve şifre anahtarı dahil"),
    };
    buttons(
        t("Delete all records", "Bütün kayıtları sil"),
        note,
        vec![danger(t("Delete all", "Tümünü sil"), Command::AskErase)],
    )
}

fn devices(cfg: &Config) -> Vec<Item> {
    let title = t("Tell when headphones connect", "Kulaklık bağlanınca bildir");
    let usb = t("Tell when a USB drive is ready", "USB sürücü hazır olunca bildir");
    let usb_note = t("A click opens it. Eject it from the tray menu", "Tıklayınca açılır. Çıkarmak için tepsi menüsünü kullan");
    vec![
        switch("headphone_flash", title, "", cfg.headphone_flash),
        switch("usb_drives", usb, usb_note, cfg.usb_drives),
    ]
}

fn about() -> Vec<Item> {
    let version = format!("{} {}", t("Version", "Sürüm"), env!("CARGO_PKG_VERSION"));
    let note = t(
        "This page writes only the line that you change. Your comments and all other lines stay.",
        "Bu sayfa yalnız değiştirdiğin satırı yazar. Yorumların ve diğer satırların yerinde kalır.",
    );
    let offline = t(
        "Adaland never goes online. \"New versions\" opens the web page in your browser.",
        "Adaland internete bağlanmaz. \"Yeni sürümler\" web sayfasını tarayıcında açar.",
    );
    let open = button(t("Open the file", "Dosyayı aç"), Command::OpenFile);
    let releases = button(t("New versions", "Yeni sürümler"), Command::OpenReleases);
    vec![
        Item::Row(buttons("Adaland", &version, vec![releases])),
        Item::Row(buttons(t("Settings file", "Ayar dosyası"), &settings::path().display().to_string(), vec![open])),
        Item::Paragraph(note.into()),
        Item::Paragraph(offline.into()),
    ]
}

#[cfg(test)]
mod tests {
    use adaland_core::config_edit;

    use super::*;

    /// Every value that the page can write must be one that the app can read.
    #[test]
    fn the_app_accepts_every_value() {
        let extra = Extra { monitors: 3, ..Extra::default() };
        // These have their own control.
        let mut keys = vec!["hotkey", "mic_hotkey", "quick_launch", "clipboard_exclude"];
        for section in 0..sections().len() {
            for item in items(section, &Config::default(), &extra) {
                let Item::Row(row) = item else { continue };
                let values = match row.control {
                    Control::Switch(on) => vec![Setting::Bool(!on)],
                    Control::Choice { options, .. } => options.into_iter().map(|o| o.1).collect(),
                    Control::Slider { min, max, .. } => vec![Setting::Int(min), Setting::Int(max)],
                    _ => continue,
                };
                for value in values {
                    let file = config_edit::set(DEFAULT_TEXT.as_bytes(), row.key, &value).unwrap();
                    let (_, warnings) = parse(std::str::from_utf8(&file).unwrap());
                    assert_eq!(warnings, vec![], "{} = {value:?}", row.key);
                }
                keys.push(row.key);
            }
        }
        for line in DEFAULT_TEXT.lines().filter(|l| !l.starts_with('#') && l.contains('=')) {
            let key = line.split('=').next().unwrap().trim();
            assert!(keys.contains(&key), "{key} has no row");
        }
    }

    #[test]
    fn a_changed_value_is_shown() {
        let cfg = Config { accent: Some(COLORS[2]), monitor: MonitorChoice::Number(2), ..Config::default() };
        let extra = Extra { monitors: 2, ..Extra::default() };
        let selected = |key: &str| {
            let found = look(&cfg, &extra).into_iter().find_map(|i| match i {
                Item::Row(Row { key: k, control: Control::Choice { selected, .. }, .. }) if k == key => Some(selected),
                _ => None,
            });
            found.unwrap()
        };
        assert_eq!((selected("accent"), selected("monitor"), selected("theme")), (Some(3), Some(4), Some(0)));
    }
}
