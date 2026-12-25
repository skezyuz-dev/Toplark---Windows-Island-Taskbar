use super::*;

fn shared() -> Arc<Shared> {
    Arc::new(Shared::new(&Config::default(), PathBuf::new(), Default::default(), Tx::new(|_| {}), std::sync::mpsc::channel().0))
}
fn app(n: &str) -> App {
    App { id: n.to_lowercase(), name: n.into(), ..Default::default() }
}
fn index(names: &[&str]) -> Index {
    let mut ix = Index::new();
    ix.set_apps(names.iter().map(|n| app(n)).collect());
    ix
}
fn titles(ix: &Index, q: &str) -> Vec<String> {
    ix.search(q, &shared()).into_iter().map(|i| i.title).collect()
}

#[test]
fn the_obvious_thing_comes_first() {
    let ix = index(&["Bluetooth Tray", "Calculator", "Blender", "Visual Studio Code", "Discord", "Settings Helper"]);
    assert_eq!(titles(&ix, "blen")[0], "Blender");
    assert_eq!(titles(&ix, "blue")[..2], ["Bluetooth Tray", "Bluetooth & devices"]);
    assert_eq!(titles(&ix, "wallpaper")[0], "Background");
    assert_eq!(titles(&ix, "dark mode")[0], "Colors");
    assert_eq!(titles(&ix, "network adapters")[0], "Network adapters");
    assert_eq!(titles(&ix, "reboot")[0], "Restart");
    assert_eq!(titles(&ix, "12*4")[0], "48");
    assert_eq!(titles(&ix, "remind me to call mum in 20 min")[0], "Remind me: Call mum");
    assert_eq!(titles(&ix, "disc").last().unwrap(), "Search the web for \"disc\"");
    assert!(titles(&ix, "  ").is_empty());
    assert_eq!(titles(&ix, "example.com").last().unwrap(), "Open example.com");
    let last = ix.search("a&b=c d", &shared()).pop().unwrap();
    assert_eq!(last.action, Action::Launch("https://www.google.com/search?q=a%26b%3Dc%20d".into()));
}
#[test]
fn claude_sessions_only_when_switched_on() {
    let ix = index(&[]);
    assert_eq!(titles(&ix, "claude")[0], "Coding sessions");
    let s = shared();
    s.set_config(&Config { claude: ClaudeConfig { enabled: false, ..Default::default() }, ..Default::default() });
    assert!(!ix.search("claude", &s).iter().any(|i| i.kind == SearchKind::Command));
}
#[test]
fn habits_break_ties() {
    let mut ix = index(&["Photo Viewer", "Photo Editor"]);
    ix.uses.insert("photo editor".into(), 9);
    assert_eq!(titles(&ix, "photo")[0], "Photo Editor");
}
#[test]
fn copied_text_is_found() {
    let s = shared();
    let clip = |id, t: &str| Clip { id, data: ClipData::Text(t.into()), pinned: false, time: chrono::Local::now(), source: "notepad.exe".into() };
    s.clips.set(Arc::new(vec![clip(1, "Meeting\nroom Zürich 4"), clip(2, "other")]));
    let r = index(&[]).search("zurich", &s);
    assert_eq!((r[0].title.as_str(), &r[0].action), ("Meeting room Zürich 4", &Action::UseClip { id: 1, paste: true, plain: false }));
}
#[test]
fn quick_with_thousands_of_names() {
    let words = ["Studio", "Photo", "Manager", "Éditeur", "Control", "Game", "Remote", "Office", "Sound", "Driver"];
    let name = |i: usize| format!("{} {} {}", words[i % 10], words[i / 10 % 10], i);
    let mut ix = Index::new();
    ix.set_apps((0..5000).map(|i| app(&name(i))).collect());
    ix.files = Arc::new((0..5000).filter_map(|i| Entry::new(format!("/home/u/Documents/{}.txt", name(i)).into(), false)).collect());
    let s = shared();
    let mut worst = Duration::ZERO;
    for q in ["s", "photo", "gmae remote", "sdioman", "zzzzzz", "studio photo 4999", "a long query that fits nothing at all"] {
        let t = Instant::now();
        ix.search(q, &s);
        worst = worst.max(t.elapsed());
    }
    eprintln!("slowest query over 10k names: {worst:?}");
    // Generous, because tests share the machine; the goal is 30 ms.
    assert!(worst < Duration::from_millis(120), "{worst:?}");
}
