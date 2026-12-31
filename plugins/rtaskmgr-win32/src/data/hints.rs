use crate::{store::RuleAct, sys};
use std::collections::HashMap;
use super::{CRITICAL, Data, Proc, group_key};

impl Data {
    pub(super) fn apply_rules(&mut self, step: u32) -> Vec<String> {
        let mut notes: Vec<String> = vec![];
        for ri in 0..self.rules.len() {
            let rule = self.rules[ri].clone();
            for p in self.procs.iter().filter(|p| rule.matches(&p.name)) {
                if let RuleAct::Priority(class) = rule.act {
                    if !CRITICAL.contains(&p.name.to_lowercase().as_str()) && sys::ensure_priority(p.pid, &p.name, class) {
                        self.rules[ri].hits += 1;
                    }
                    continue;
                }
                // An explicit priority takes precedence over the CPU-threshold lowering rule.
                if rule.act == RuleAct::Lower && self.rules.iter().any(|r| matches!(r.act, RuleAct::Priority(_)) && r.matches(&p.name)) {
                    self.rule_cnt.remove(&(ri, p.pid));
                    continue;
                }
                if p.cpu > rule.cpu && !CRITICAL.contains(&p.name.to_lowercase().as_str()) {
                    let c = self.rule_cnt.entry((ri, p.pid)).or_insert(0);
                    *c += step;
                    if *c >= rule.secs {
                        *c = 0;
                        match rule.act {
                            RuleAct::Priority(_) => unreachable!(),
                            RuleAct::Lower => {
                                let now = sys::priority_name(p.pid); // «Низкий» уже ниже: не повышать
                                if now != sys::PRIORITIES[0].0 && now != sys::PRIORITIES[1].0 && sys::set_priority(p.pid, sys::PRIORITIES[1].1) {
                                    notes.push(tf!("Правило: «{}» (PID {}) грузил ЦП > {:.0}% — приоритет понижен", "Rule: '{}' (PID {}) used CPU > {:.0}% - priority lowered", lo: "ກົດ: '{}' (PID {}) ໃຊ້ CPU > {:.0}% - ຫຼຸດຄວາມສຳຄັນແລ້ວ", ar: "القاعدة: «{}» (PID {}) استخدم CPU > {:.0}% - خُفضت الأولوية", ja: "ルール: '{}' (PID {}) が CPU {:.0}% 超を使用 - 優先度を下げました", pt: "Regra: '{}' (PID {}) usou CPU > {:.0}% - prioridade reduzida", zh: "规则：「{}」（PID {}）CPU 占用超过 {:.0}%——已降低优先级", es: "Regla: «{}» (PID {}) usó CPU > {:.0}%; prioridad reducida", de: "Regel: „{}“ (PID {}) hat CPU > {:.0} % genutzt - Priorität gesenkt", fr: "Règle : la priorité de '{}' (PID {}) a été réduite après une utilisation du processeur > { :.0} %", tr: "Kural: '{}' (PID {}) CPU'yu %{:.0} kullandı; önceliği düşürüldü", tw: "規則：「{}」（PID {}）的 CPU 使用率超過 {:.0}%——已降低優先順序", uk: "Правило: «{}» (PID {}) навантажував ЦП > {:.0}% — пріоритет знижено", pl: "Reguła: „{}” (PID {}) zużywał CPU > {:.0}% – obniżono priorytet", p.name, p.pid, rule.cpu));
                                    self.rules[ri].hits += 1;
                                }
                            }
                            RuleAct::Notify => {
                                notes.push(tf!("«{}» (PID {}) грузит ЦП больше {:.0}% уже {} с", "'{}' (PID {}) has used more than {:.0}% CPU for {} s", lo: "'{}' (PID {}) ໃຊ້ CPU ເກີນ {:.0}% ເປັນເວລາ {} ວິນາທີ", ar: "«{}» (PID {}) استخدم أكثر من {:.0}% من CPU لمدة {} ث", ja: "'{}' (PID {}) が CPU を {:.0}% 超、{} 秒間使用しています", pt: "'{}' (PID {}) usa mais de {:.0}% da CPU há {} s", zh: "「{}」（PID {}）已占用超过 {:.0}% 的 CPU，持续 {} 秒", es: "«{}» (PID {}) ha usado más del {:.0}% de CPU durante {} s", de: "„{}“ (PID {}) hat mehr als {:.0} % CPU für {} s genutzt", fr: "'{}' (PID {}) a utilisé plus de { :.0} % du processeur pendant {} s", tr: "'{}' (PID {}) CPU'yu %{:.0} üzerinde {} sn kullandı", tw: "「{}」（PID {}）的 CPU 使用率已超過 {:.0}% 達 {} 秒", uk: "«{}» (PID {}) навантажує ЦП понад {:.0}% уже {} с", pl: "„{}” (PID {}) zużywa ponad {:.0}% CPU od {} s", p.name, p.pid, rule.cpu, rule.secs));
                                self.rules[ri].hits += 1;
                            }
                        }
                    }
                } else {
                    self.rule_cnt.remove(&(ri, p.pid));
                }
            }
        }
        notes
    }

    /// Главный потребитель ЦП по среднему за 30 с: «имя (N%)».
    pub(super) fn top_consumer(&self) -> String {
        let mut g: HashMap<String, (String, f32)> = HashMap::new();
        for p in &self.procs {
            let e = g.entry(group_key(&p.name)).or_insert((p.name.clone(), 0.0));
            e.1 += p.avg;
        }
        g.into_values().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(String::new(), |(n, v)| format!("{n} ({v:.0}%)"))
    }

    /// Подсказки «что сейчас тормозит» по текущим данным.
    pub fn hints(&self) -> Vec<String> {
        let mut out = vec![];
        let mut groups: HashMap<String, Vec<&Proc>> = HashMap::new();
        for p in &self.procs {
            groups.entry(group_key(&p.name)).or_default().push(p);
        }
        let disp = |g: &[&Proc]| if g.len() > 1 { trf!("rtaskmgr.pcs", g[0].name, g.len()) } else { g[0].name.clone() };
        let avg = |g: &Vec<&Proc>| g.iter().map(|p| p.avg).sum::<f32>();
        let mut gs: Vec<&Vec<&Proc>> = groups.values().collect();
        gs.sort_by(|a, b| avg(b).total_cmp(&avg(a)));
        for g in gs.iter().take(3) {
            let (a, now): (f32, f32) = (avg(g), g.iter().map(|p| p.cpu).sum());
            if a >= 8.0 {
                let mut t = tf!("ЦП: «{}» занимает в среднем {a:.0}% за последние 30 с (сейчас {now:.0}%).", "CPU: '{}' averages {a:.0}% over the last 30 s (now {now:.0}%).", lo: "CPU: '{}' ສະເລ່ຍ {a:.0}% ໃນ 30 ວິນາທີຫຼ້າສຸດ (ຕອນນີ້ {now:.0}%).", ar: "CPU: متوسط «{}» هو {a:.0}% خلال آخر 30 ثانية (الآن {now:.0}%).", ja: "CPU: '{}' は直近 30 秒の平均で {a:.0}% を使用 (現在 {now:.0}%)。", pt: "CPU: '{}' usa em média {a:.0}% nos últimos 30 s (agora {now:.0}%).", zh: "CPU：「{}」最近 30 秒平均 {a:.0}%（当前 {now:.0}%）。", es: "CPU: «{}» promedia {a:.0}% en los últimos 30 s (ahora {now:.0}%).", de: "CPU: „{}“ liegt in den letzten 30 s im Durchschnitt bei {a:.0} % (jetzt {now:.0} %).", fr: "Processeur : '{}' a une moyenne de {a :.0} % sur les 30 dernières s (actuellement {now :.0} %).", tr: "CPU: '{}' son 30 sn ortalaması %{a:.0} (şimdi %{now:.0}).", tw: "CPU：「{}」過去 30 秒平均為 {a:.0}%（目前 {now:.0}%）。", uk: "ЦП: «{}» займає в середньому {a:.0}% за останні 30 с (зараз {now:.0}%).", pl: "Procesor: „{}” zużywa średnio {a:.0}% w ostatnich 30 s (teraz {now:.0}%).", disp(g));
                if g[0].name.eq_ignore_ascii_case("svchost.exe") {
                    let top = g.iter().max_by(|x, y| x.avg.total_cmp(&y.avg)).unwrap();
                    if let Some(s) = self.svc_pids.get(&top.pid) {
                        t += &trf!("rtaskmgr.the_busiest_svchost_pid_hosts_services", top.pid, s.iter().take(5).cloned().collect::<Vec<_>>().join(", "));
                    }
                }
                out.push(t);
            }
        }
        if self.mem_pct >= 80.0 {
            gs.sort_by_key(|g| std::cmp::Reverse(g.iter().map(|p| p.mem).sum::<u64>()));
            let top: Vec<String> = gs.iter().take(3).map(|g| format!("{} — {}", disp(g), crate::ui::fmt_mem(g.iter().map(|p| p.mem).sum()))).collect();
            out.push(tf!("Память занята на {:.0}%. Больше всего у: {}.", "Memory is {:.0}% used. Biggest users: {}.", lo: "ໃຊ້ໜ່ວຍຄວາມຈຳແລ້ວ {:.0}%. ຕົວທີ່ໃຊ້ຫຼາຍສຸດ: {}.", ar: "الذاكرة مستخدمة بنسبة {:.0}%. أكبر المستخدمين: {}.", ja: "メモリ使用率 {:.0}%。使用量の多いもの: {}。", pt: "Memória {:.0}% em uso. Maiores consumidores: {}.", zh: "内存已使用 {:.0}%。占用最多的进程：{}。", es: "La memoria está usada al {:.0}%. Los que más usan: {}.", de: "Der Arbeitsspeicher ist zu {:.0} % belegt. Größte Verbraucher: {}.", fr: "La mémoire est utilisée à { :.0} %. Principaux consommateurs : {}.", tr: "Belleğin %{:.0} kadarı kullanımda. En büyük kullanıcılar: {}.", tw: "記憶體已使用 {:.0}%。佔用最多者：{}。", uk: "Пам'ять зайнята на {:.0}%. Найбільше у: {}.", pl: "Zajęte jest {:.0}% pamięci. Najwięcej zużywają: {}.", self.mem_pct, top.join("; ")));
        }
        let io = self.sample.disk_read + self.sample.disk_write;
        if io > 150.0 * 1_048_576.0 || self.sample.disk_active > 90.0 {
            out.push(tf!("Диск загружен на {:.0}% (чтение+запись {:.0} МБ/с).", "Disk is {:.0}% busy (read+write {:.0} MB/s).", lo: "ດິສກ໌ເຮັດວຽກ {:.0}% (ອ່ານ+ຂຽນ {:.0} MB/s).", ar: "القرص مشغول بنسبة {:.0}% (قراءة+كتابة {:.0} MB/s).", ja: "ディスクの使用率 {:.0}% (読み取り+書き込み {:.0} MB/秒)。", pt: "O disco está {:.0}% ocupado (leitura+gravação {:.0} MB/s).", zh: "磁盘忙碌 {:.0}%（读+写 {:.0} MB/s）。", es: "El disco está ocupado al {:.0}% (lectura+escritura {:.0} MB/s).", de: "Der Datenträger ist zu {:.0} % ausgelastet (Lesen+Schreiben {:.0} MB/s).", fr: "Le disque est actif à { :.0} % (lecture + écriture : { :.0} Mo/s).", tr: "Disk %{:.0} meşgul (okuma+yazma {:.0} MB/sn).", tw: "磁碟忙碌度 {:.0}%（讀寫合計 {:.0} MB/s）。", uk: "Диск завантажено на {:.0}% (читання+запис {:.0} МБ/с).", pl: "Dysk jest zajęty w {:.0}% (odczyt+zapis {:.0} MB/s).", self.sample.disk_active, io / 1_048_576.0));
        }
        if self.etw.is_some() {
            gs.sort_by(|a, b| b.iter().map(|p| p.net).sum::<f64>().total_cmp(&a.iter().map(|p| p.net).sum::<f64>()));
            if let Some(g) = gs.first() {
                let n: f64 = g.iter().map(|p| p.net).sum();
                if n > 1_000_000.0 {
                    out.push(tf!("Сеть: «{}» передаёт {:.1} МБ/с — больше всех остальных.", "Network: '{}' moves {:.1} MB/s - more than any other.", lo: "ເຄືອຂ່າຍ: '{}' ຮັບສົ່ງ {:.1} MB/s - ຫຼາຍກວ່າຕົວອື່ນ.", ar: "الشبكة: «{}» ينقل {:.1} MB/s - أكثر من أي عملية أخرى.", ja: "ネットワーク: '{}' が {:.1} MB/秒を転送中 - 他のどれよりも多い。", pt: "Rede: '{}' transfere {:.1} MB/s - mais que qualquer outro.", zh: "网络：「{}」传输 {:.1} MB/s——比其他任何进程都多。", es: "Red: «{}» mueve {:.1} MB/s, más que ningún otro.", de: "Netzwerk: „{}“ überträgt {:.1} MB/s - mehr als jeder andere.", fr: "Réseau : '{}' transfère { :.1} Mo/s, plus que tout autre processus.", tr: "Ağ: '{}' {:.1} MB/sn aktarıyor; diğerlerinden fazla.", tw: "網路：「{}」傳輸速度達 {:.1} MB/s——高於其他所有處理程序。", uk: "Мережа: «{}» передає {:.1} МБ/с — більше за всіх інших.", pl: "Sieć: „{}” przesyła {:.1} MB/s – więcej niż jakikolwiek inny proces.", disp(g), n / 1e6));
                }
            }
        }
        let high: Vec<String> = gs.iter().filter(|g| g.iter().any(|p| p.reasons.iter().any(|r| r.sev == 3))).map(|g| disp(g)).take(5).collect();
        if !high.is_empty() {
            out.push(trf!("rtaskmgr.suspicious_processes_high_severity_hover", high.join(", ")));
        }
        if self.cpu_total > 90.0 {
            out.push(tr!("rtaskmgr.cpu_is_almost_fully_used_sort_processes").into());
        }
        for (pid, title) in &self.hung {
            let name = self.procs.iter().find(|p| p.pid == *pid).map_or_else(|| format!("PID {pid}"), |p| p.name.clone());
            out.push(trf!("rtaskmgr.not_responding_the_window_hangs_wait_or", name = name, title = title));
        }
        let drv = self.dpc_pct + self.intr_pct;
        if drv >= 5.0 {
            out.push(tf!("Драйверы заняли {:.1}% времени ЦП (DPC {:.1}%, прерывания {:.1}%; норма — до 2%). Так выглядит «драйвер тормозит систему»: трещит звук, дёргается мышь, проседают кадры. Чаще всего виноваты Wi-Fi/сеть, звук, видеодрайвер или USB: обновите их или отключайте по очереди в диспетчере устройств.", "Drivers took {:.1}% of CPU time (DPC {:.1}%, interrupts {:.1}%; normal is under 2%). This is what 'a driver slows the system down' looks like: crackling audio, jerky mouse, frame drops. Usually Wi-Fi/network, audio, graphics or USB drivers: update them or disable them one by one in Device Manager.", lo: "ໄດຣເວີໃຊ້ເວລາ CPU {:.1}% (DPC {:.1}%, interrupts {:.1}%; ປົກກະຕິຕ່ຳກວ່າ 2%). ນີ້ແມ່ນອາການ 'ໄດຣເວີເຮັດໃຫ້ລະບົບຊ້າ': ສຽງແຕກ, ເມົາສ໌ກະຕຸກ, ເຟຣມຕົກ. ສ່ວນຫຼາຍແມ່ນໄດຣເວີ Wi-Fi/ເຄືອຂ່າຍ, ສຽງ, ກາດຈໍ ຫຼື USB: ໃຫ້ອັບເດດ ຫຼື ລອງປິດເທື່ອລະຕົວໃນ Device Manager.", ar: "استغرقت برامج التشغيل {:.1}% من وقت CPU (DPC {:.1}%، والمقاطعات {:.1}%؛ الطبيعي أقل من 2%). هكذا يبدو «برنامج تشغيل يبطئ النظام»: صوت متقطع، وماوس متعثر، وانخفاض الإطارات. عادةً برامج تشغيل Wi-Fi/الشبكة أو الصوت أو الرسومات أو USB: حدّثها أو عطّلها واحدًا تلو الآخر في إدارة الأجهزة.", ja: "ドライバーが CPU 時間の {:.1}% を使用 (DPC {:.1}%、割り込み {:.1}%。正常値は 2% 未満)。これが「ドライバーがシステムを遅くする」状態です: 音が途切れる、マウスがぎこちない、フレーム落ち。多くは Wi-Fi/ネットワーク、オーディオ、グラフィックス、USB のドライバーが原因です。更新するか、デバイス マネージャーで 1 つずつ無効にしてください。", pt: "Os drivers consumiram {:.1}% do tempo da CPU (DPC {:.1}%, interrupções {:.1}%; o normal é menos de 2%). É assim que parece 'um driver deixa o sistema lento': áudio chiando, mouse travando, queda de quadros. Em geral são drivers de Wi-Fi/rede, áudio, vídeo ou USB: atualize-os ou desative-os um a um no Gerenciador de Dispositivos.", zh: "驱动程序占用了 {:.1}% 的 CPU 时间（DPC {:.1}%，中断 {:.1}%；正常应低于 2%）。这就是「驱动程序拖慢系统」的样子：音频爆音、鼠标卡顿、掉帧。通常是 Wi-Fi/网络、声卡、显卡或 USB 驱动：请更新它们，或在设备管理器中逐个禁用排查。", es: "Los controladores se llevaron el {:.1}% del tiempo de CPU (DPC {:.1}%, interrupciones {:.1}%; lo normal es menos del 2%). Así se ve «un controlador ralentiza el sistema»: audio con chasquidos, mouse a saltos, caídas de fotogramas. Suelen ser los controladores de Wi-Fi/red, audio, gráficos o USB: actualízalos o desactívalos de uno en uno en el Administrador de dispositivos.", de: "Treiber haben {:.1} % der CPU-Zeit beansprucht (DPC {:.1} %, Interrupts {:.1} %; normal ist unter 2 %). So sieht es aus, wenn „ein Treiber das System ausbremst“: knisterndes Audio, ruckelnde Maus, Bildaussetzer. Meist sind es WLAN-/Netzwerk-, Audio-, Grafik- oder USB-Treiber: Aktualisieren Sie sie oder deaktivieren Sie sie nacheinander im Geräte-Manager.", fr: "Les pilotes ont consommé { :.1} % du temps processeur (DPC { :.1} %, interruptions { :.1} % ; la normale est inférieure à 2 %). Cela peut provoquer des grésillements audio, une souris saccadée ou des pertes d’images. Les pilotes Wi-Fi/réseau, audio, graphiques ou USB sont souvent en cause : mettez-les à jour ou désactivez-les un à un dans le Gestionnaire de périphériques.", tr: "Sürücüler CPU süresinin %{:.1} kadarını kullandı (DPC %{:.1}, kesmeler %{:.1}; normalde %2'nin altında). Ses cızırtısı, takılan fare ve FPS düşüşü buna işaret edebilir. Genellikle Wi-Fi/ağ, ses, ekran kartı veya USB sürücüleri sorumludur; Aygıt Yöneticisi'nde güncelleyerek ya da tek tek kapatarak kontrol et.", tw: "驅動程式佔用了 {:.1}% 的 CPU 時間（DPC {:.1}%、中斷 {:.1}%；正常應低於 2%）。這就是「驅動程式拖慢系統」的典型現象：音效爆音、滑鼠頓挫、畫面掉幀。通常是 Wi-Fi／網路、音效、顯示卡或 USB 驅動程式所致：請更新它們，或在裝置管理員中逐一停用以排查。", uk: "Драйвери зайняли {:.1}% часу ЦП (DPC {:.1}%, переривання {:.1}%; норма — до 2%). Так виглядає «драйвер гальмує систему»: тріщить звук, сіпається миша, падає частота кадрів. Найчастіше винні Wi-Fi/мережа, звук, відеодрайвер або USB: оновіть їх або вимикайте по черзі в Диспетчері пристроїв.", pl: "Sterowniki zajęły {:.1}% czasu procesora (DPC {:.1}%, przerwania {:.1}%; norma to poniżej 2%). Tak właśnie wygląda „sterownik spowalnia system”: trzaski w dźwięku, szarpiąca mysz, gubione klatki. Zwykle winne są sterowniki Wi-Fi/sieci, dźwięku, grafiki lub USB: zaktualizuj je lub wyłączaj po kolei w Menedżerze urządzeń.", drv, self.dpc_pct, self.intr_pct));
        }
        if self.sample.disk_ms > 50.0 && self.sample.disk_active > 50.0 {
            out.push(tf!("Диск отвечает медленно: {:.0} мс на запрос при загрузке {:.0}% (у SSD норма — единицы мс). Если это HDD, программы и игры с него будут грузиться долго; если SSD — проверьте его здоровье и свободное место.", "The disk responds slowly: {:.0} ms per request at {:.0}% busy (an SSD normally takes a few ms). On an HDD apps and games load slowly; on an SSD check its health and free space.", lo: "ດິສກ໌ຕອບສະໜອງຊ້າ: {:.0} ms ຕໍ່ຄຳຂໍ ຂະນະເຮັດວຽກ {:.0}% (SSD ປົກກະຕິໃຊ້ແຕ່ບໍ່ເທົ່າໃດ ms). ໃນ HDD ແອັບ ແລະ ເກມຈະໂຫຼດຊ້າ; ໃນ SSD ໃຫ້ກວດສອບສຸຂະພາບ ແລະ ພື້ນທີ່ວ່າງ.", ar: "يستجيب القرص ببطء: {:.0} ms لكل طلب عند انشغال {:.0}% (يستغرق SSD عادةً بضع ms). على HDD تُحمّل التطبيقات والألعاب ببطء؛ وعلى SSD تحقق من صحته ومساحته الحرة.", ja: "ディスクの応答が遅い: 使用率 {1:.0}% で 1 要求あたり {0:.0} ms (SSD は通常数 ms)。HDD ではアプリやゲームの読み込みが遅くなります。SSD では健康状態と空き容量を確認してください。", pt: "O disco responde devagar: {:.0} ms por solicitação com {:.0}% de uso (um SSD normalmente leva poucos ms). Em um HDD, apps e jogos carregam devagar; em um SSD, verifique a saúde e o espaço livre.", zh: "磁盘响应缓慢：忙碌 {1:.0}% 时每次请求 {0:.0} ms（SSD 通常只需几毫秒）。在 HDD 上应用和游戏加载会变慢；在 SSD 上请检查其健康状态和可用空间。", es: "El disco responde lento: {:.0} ms por solicitud con un {:.0}% de ocupación (un SSD suele tardar unos pocos ms). En un HDD las apps y los juegos cargan lento; en un SSD revisa su estado y el espacio libre.", de: "Der Datenträger reagiert langsam: {:.0} ms pro Anforderung bei {:.0} % Auslastung (eine SSD braucht normalerweise wenige ms). Auf einer HDD laden Apps und Spiele langsam; bei einer SSD prüfen Sie deren Zustand und freien Speicher.", fr: "Le disque répond lentement : { :.0} ms par requête avec { :.0} % d’activité (un SSD met normalement quelques ms). Sur un HDD, les applications et les jeux se chargent lentement ; sur un SSD, vérifiez son état et l’espace libre.", tr: "Disk her isteğe {:.0} ms'de yanıt veriyor ve %{:.0} meşgul (SSD normalde birkaç ms sürer). HDD'de uygulamalar/oyunlar yavaş açılır; SSD'de sağlık ve boş alanı kontrol et.", tw: "磁碟回應緩慢，平均回應時間為 {:.0} ms，忙碌度為 {:.0}%（SSD 正常僅需數毫秒）。若為 HDD，應用程式與遊戲載入會較慢；若為 SSD，請檢查其健康狀況與可用空間。", uk: "Диск відповідає повільно: {:.0} мс на запит за навантаження {:.0}% (для SSD норма — кілька мс). Якщо це HDD, програми й ігри з нього завантажуватимуться довго; якщо SSD — перевірте його стан і вільне місце.", pl: "Dysk odpowiada powoli: {:.0} ms na żądanie przy obciążeniu {:.0}% (SSD zwykle potrzebuje kilku ms). Na HDD aplikacje i gry wczytują się powoli; w przypadku SSD sprawdź jego kondycję i wolne miejsce.", self.sample.disk_ms, self.sample.disk_active));
        }
        if let Some(dk) = paging_thrash_disk(&self.sample.disks, self.sample.mem_pages_per_sec, self.mem_pct, |dk| {
            crate::hw::has_page_file(&dk.letters)
                || self.pools.iter().any(|p| p.members.contains(&dk.number) && crate::hw::has_page_file(&p.letters))
        }) {
            out.push(tf!("Подкачка ОЗУ↔диск (Диск {}): {:.0} стр./с при отклике {:.1} мс. Нехватка памяти перегружает диск — закройте лишние приложения.", "RAM↔Disk paging thrash (Disk {}): {:.0} pages/s at {:.1} ms latency. Memory pressure is saturating the disk - close memory-heavy apps.", ar: "ضغط التبديل بين الذاكرة والقرص (القرص {}): {:.0} صفحة/ث عند زمن استجابة {:.1} ms. نقص الذاكرة يرهق القرص — أغلق التطبيقات الزائدة.", ja: "RAM↔ディスクのページング過負荷 (ディスク {0}): 応答 {2:.1} ms で {1:.0} ページ/秒。メモリ不足がディスクを圧迫しています。不要なアプリを閉じてください。", pt: "Paginação intensa RAM↔disco (Disco {}): {:.0} pág./s com latência de {:.1} ms. Falta de memória está saturando o disco — feche apps pesados.", zh: "内存↔磁盘分页抖动（磁盘 {}）：{:.0} 页/秒，延迟 {:.1} ms。内存不足正在拖慢磁盘，请关闭多余程序。", cs: "Silné stránkování RAM↔disk (Disk {}): {:.0} str./s při odezvě {:.1} ms. Nedostatek paměti přetěžuje disk — zavřete náročné aplikace.", es: "Paginación intensa RAM↔disco (Disco {}): {:.0} pág./s con latencia de {:.1} ms. La falta de memoria satura el disco: cierra aplicaciones pesadas.", de: "RAM↔Datenträger-Auslagerung (Datenträger {}): {:.0} Seiten/s bei {:.1} ms Latenz. Speichermangel überlastet das Laufwerk – schließen Sie große Apps.", fr: "Pagination RAM↔disque intensive (Disque {}) : {:.0} pages/s à {:.1} ms de latence. Le manque de mémoire sature le disque — fermez les applications lourdes.", tr: "RAM↔disk sayfalama yoğunluğu (Disk {}): {:.0} sayfa/sn, {:.1} ms gecikme. Bellek yetersizliği diski dolduruyor — ağır uygulamaları kapatın.", tw: "記憶體↔磁碟分頁抖動（磁碟 {}）：{:.0} 頁/秒，延遲 {:.1} ms。記憶體不足正使磁碟飽和，請關閉佔用大量記憶體的程式。", ko: "RAM↔디스크 페이징 과부하 (디스크 {0}): 응답 {2:.1} ms에서 {1:.0} 페이지/초. 메모리 부족이 디스크를 포화시키고 있습니다. 불필요한 앱을 닫으세요.", uk: "Інтенсивна підкачка ОЗП↔диск (Диск {}): {:.0} стор./с при відгуку {:.1} мс. Брак пам'яті перевантажує диск — закрийте зайві програми.", pl: "Intensywne stronicowanie RAM↔dysk (Dysk {}): {:.0} str./s przy opóźnieniu {:.1} ms. Brak pamięci przeciąża dysk — zamknij zbędne aplikacje.", dk.number, self.sample.mem_pages_per_sec, dk.ms));
        }
        let total = self.mem_total;
        if total > 0 && self.sample.mem_free < total / 20 && self.sample.mem_standby > 1 << 30 {
            out.push(trf!("rtaskmgr.almost_no_free_memory_while_the_standby", crate::ui::fmt_mem(self.sample.mem_free), crate::ui::fmt_mem(self.sample.mem_standby)));
        }
        if out.is_empty() {
            out.push(tr!("rtaskmgr.all_good_no_process_uses_noticeably_more").into());
        }
        if self.cpu_has_prev && drv < 5.0 {
            out.push(tf!("Драйверы в норме: DPC {:.1}%, прерывания {:.1}% времени ЦП.", "Drivers are fine: DPC {:.1}%, interrupts {:.1}% of CPU time.", lo: "ໄດຣເວີປົກກະຕິ: DPC {:.1}%, interrupts {:.1}% ຂອງເວລາ CPU.", ar: "برامج التشغيل سليمة: DPC {:.1}%، والمقاطعات {:.1}% من وقت CPU.", ja: "ドライバーは正常: DPC {:.1}%、割り込み {:.1}% (CPU 時間に対して)。", pt: "Drivers em ordem: DPC {:.1}%, interrupções {:.1}% do tempo da CPU.", zh: "驱动程序正常：DPC 占 {:.1}%，中断占 CPU 时间的 {:.1}%。", es: "Los controladores están bien: DPC {:.1}%, interrupciones {:.1}% del tiempo de CPU.", de: "Treiber sind in Ordnung: DPC {:.1} %, Interrupts {:.1} % der CPU-Zeit.", fr: "Les pilotes fonctionnent normalement : DPC { :.1} %, interruptions { :.1} % du temps processeur.", tr: "Sürücüler iyi durumda: DPC %{:.1}, kesmeler CPU süresinin %{:.1} kadarı.", tw: "驅動程式正常：DPC 佔 {:.1}%，中斷佔 CPU 時間的 {:.1}%。", uk: "Драйвери в нормі: DPC {:.1}%, переривання {:.1}% часу ЦП.", pl: "Sterowniki w porządku: DPC {:.1}%, przerwania {:.1}% czasu procesora.", self.dpc_pct, self.intr_pct));
        }
        if self.is_admin {
            out.extend(boot_hint(crate::startup::boot_log()));
        }
        out
    }
}

/// Picks the first disk experiencing RAM↔disk paging thrash, gated on disks that actually host a pagefile.
pub(crate) fn paging_thrash_disk(
    disks: &[crate::perf::DiskSample],
    pages_per_sec: f64,
    mem_pct: f32,
    mut has_pagefile: impl FnMut(&crate::perf::DiskSample) -> bool,
) -> Option<&crate::perf::DiskSample> {
    disks.iter().find(|dk| {
        crate::perf::classify_saturation(dk.active, dk.ms, dk.queue_len, pages_per_sec, mem_pct, has_pagefile(dk))
            == crate::perf::DiskSaturation::PagingThrash
    })
}

/// Последние загрузки Windows и что их замедлило (журнал Diagnostics-Performance).
pub fn boot_hint(log: &crate::startup::BootLog) -> Option<String> {
    let s = |ms: u32| crate::model::dec(ms as f64 / 1000.0, 0);
    let first = log.boots.first()?;
    let times: Vec<String> = log.boots.iter().take(5).map(|b| s(b.1)).collect();
    let mut t = trf!("rtaskmgr.windows_boot_last_s_s_to_the_desktop_bef", s(first.1), first.0, s(first.2), times[1..].join(", "));
    if times.len() == 1 {
        t = trf!("rtaskmgr.windows_boot_s_s_to_the_desktop", s(first.1), first.0, s(first.2));
    }
    let slow: Vec<String> = log.slow.iter().take(5).map(|x| trf!("rtaskmgr.s", if x.1.is_empty() { &x.0 } else { &x.1 }, crate::model::dec(x.2 as f64 / 1000.0, 1))).collect();
    if !slow.is_empty() {
        t += &trf!("rtaskmgr.the_worst_slowdowns_disable_them_on_the", slow.join(", "));
    }
    Some(t)
}

#[cfg(test)]
mod boot_tests {
    #[test]
    fn boot_hint_text() {
        let mut log = crate::startup::BootLog::default();
        assert_eq!(super::boot_hint(&log), None);
        log.boots = vec![("2026-11-20 08:15".into(), 41_000, 15_000), ("2026-11-19 09:00".into(), 52_400, 18_000)];
        log.slow = vec![("onedrive.exe".into(), "Microsoft OneDrive".into(), 2100)];
        let h = super::boot_hint(&log).unwrap();
        assert!(h.contains("последняя 41 с") && h.contains("Предыдущие: 52 с") && h.contains("Microsoft OneDrive (+2,1 с)"), "{h}");
    }

    #[test]
    fn driver_hint_follows_cpu_has_prev_and_threshold() {
        let mut d = crate::data::Data::new(crate::store::Settings::default());
        d.cpu_has_prev = false;
        d.dpc_pct = 0.2;
        d.intr_pct = 0.1;
        assert!(!d.hints().iter().any(|h| h.contains("DPC")));

        d.cpu_has_prev = true;
        assert!(d.hints().iter().any(|h| h.contains("Драйверы в норме") && h.contains("DPC 0.2%")));

        d.dpc_pct = 4.0;
        d.intr_pct = 1.5;
        let hs = d.hints();
        assert!(hs.iter().any(|h| h.contains("Драйверы заняли")));
        assert!(!hs.iter().any(|h| h.contains("Драйверы в норме")));
    }

    #[test]
    fn data_hints_reports_paging_thrash_under_memory_pressure() {
        let Some(pf_letter) = ["C:", "D:", "E:", "F:"].into_iter().find(|l| crate::hw::has_page_file(l)) else {
            return;
        };
        let mut d = crate::data::Data::new(crate::store::Settings::default());
        d.sample.mem_pages_per_sec = 40.0;
        d.sample.disks = vec![crate::perf::DiskSample {
            number: 0,
            letters: pf_letter.into(),
            active: 65.0,
            rd: 0.0,
            wr: 0.0,
            ms: 28.0,
            queue_len: 1.5,
            split_io: 0.0,
        }];
        d.mem_pct = 55.0;
        assert!(!d.hints().iter().any(|h| h.contains("Подкачка ОЗУ↔диск")));
        d.mem_pct = 86.0;
        assert!(d.hints().iter().any(|h| h.contains("Подкачка ОЗУ↔диск (Диск 0)")));
    }

    #[test]
    fn paging_thrash_disk_skips_non_pagefile_drives_and_respects_mem_gate() {
        let game_hdd = crate::perf::DiskSample { number: 0, letters: "D:".into(), active: 95.0, ms: 40.0, queue_len: 3.0, ..Default::default() };
        let sys_hdd = crate::perf::DiskSample { number: 1, letters: "C:".into(), active: 85.0, ms: 30.0, queue_len: 2.0, ..Default::default() };
        let disks = [game_hdd, sys_hdd];
        // Even though Disk 0 (D:) comes first and is busy, only Disk 1 (C:) hosts the pagefile -> picks Disk 1.
        let picked = super::paging_thrash_disk(&disks, 25.0, 90.0, |dk| dk.letters.contains("C:"));
        assert_eq!(picked.map(|d| d.number), Some(1));
        // Below 80% memory usage, no disk is attributed to paging thrash.
        assert!(super::paging_thrash_disk(&disks, 25.0, 75.0, |dk| dk.letters.contains("C:")).is_none());
    }
}

