//! Stock Start links, not arbitrary files with the same basename. Keep the path for launching and pins.
use super::{Query, own_start_menus, score_query};
use crate::Lang;
use std::sync::LazyLock;

struct Tool {
    link: &'static str,
    // Same order as Lang::code: en ru ja pt zh cs es de fr tr zh-TW ko uk ar pl id nl it lo ca.
    labels: [&'static str; 20],
}

static TOOLS: &[Tool] = &[
    Tool { link: r"Administrative Tools.lnk", labels: ["Windows Tools", "Средства Windows", "Windows ツール", "Ferramentas do Windows", "Windows 工具", "Nástroje Windows", "Herramientas de Windows", "Windows-Tools", "Outils Windows", "Windows Araçları", "Windows 工具", "Windows 도구", "Засоби Windows", "أدوات Windows", "Narzędzia systemu Windows", "Alat Windows", "Windows-hulpprogramma's", "Strumenti di Windows", "ເຄື່ອງມື Windows", "Eines de Windows"] },
    Tool { link: r"File Explorer.lnk", labels: ["File Explorer", "Проводник", "エクスプローラー", "Explorador de Arquivos", "文件资源管理器", "Průzkumník souborů", "Explorador de archivos", "Explorer", "Explorateur de fichiers", "Dosya Gezgini", "檔案總管", "파일 탐색기", "Провідник", "مستكشف الملفات", "Eksplorator plików", "File Explorer", "Verkenner", "Esplora file", "ຕົວສຳຫຼວດໄຟລ໌", "Explorador de fitxers"] },
    Tool { link: r"Accessibility\LiveCaptions.lnk", labels: ["Live Captions", "Живые субтитры", "ライブ キャプション", "Legendas ao vivo", "实时字幕", "Živé titulky", "Subtítulos en directo", "Liveuntertitel", "Sous-titres en direct", "Canlı açıklamalı alt yazılar", "即時輔助字幕", "라이브 캡션", "Динамічні субтитри", "التسميات التوضيحية المباشرة", "Napisy na żywo", "Keterangan Langsung", "Live-ondertiteling", "Sottotitoli in tempo reale", "ຄຳບັນຍາຍສົດ", "Subtítols en directe"] },
    Tool { link: r"Accessibility\Magnify.lnk", labels: ["Magnifier", "Экранная лупа", "拡大鏡", "Lupa", "放大镜", "Lupa", "Lupa", "Bildschirmlupe", "Loupe", "Büyüteç", "放大鏡", "돋보기", "Екранна лупа", "المكبّر", "Lupa", "Kaca Pembesar", "Vergrootglas", "Lente di ingrandimento", "ແວ່ນຂະຫຍາຍ", "Lupa"] },
    Tool { link: r"Accessibility\Narrator.lnk", labels: ["Narrator", "Экранный диктор", "ナレーター", "Narrador", "讲述人", "Předčítání", "Narrador", "Sprachausgabe", "Narrateur", "Ekran Okuyucusu", "朗讀程式", "내레이터", "Екранний диктор", "الراوي", "Narrator", "Narator", "Verteller", "Assistente vocale", "ຕົວອ່ານໜ້າຈໍ", "Narrador"] },
    Tool { link: r"Accessibility\On-Screen Keyboard.lnk", labels: ["On-Screen Keyboard", "Экранная клавиатура", "スクリーン キーボード", "Teclado Virtual", "屏幕键盘", "Klávesnice na obrazovce", "Teclado en pantalla", "Bildschirmtastatur", "Clavier visuel", "Ekran Klavyesi", "螢幕小鍵盤", "화상 키보드", "Екранна клавіатура", "لوحة المفاتيح على الشاشة", "Klawiatura ekranowa", "Keyboard di Layar", "Schermtoetsenbord", "Tastiera su schermo", "ແປ້ນພິມເທິງໜ້າຈໍ", "Teclat en pantalla"] },
    Tool { link: r"Accessibility\VoiceAccess.lnk", labels: ["Voice Access", "Голосовой доступ", "音声アクセス", "Acesso por voz", "语音访问", "Hlasový přístup", "Acceso por voz", "Sprachzugriff", "Accès vocal", "Sesli erişim", "語音控制", "음성 액세스", "Голосовий доступ", "الوصول الصوتي", "Dostęp głosowy", "Akses Suara", "Spraaktoegang", "Accesso vocale", "ການເຂົ້າເຖິງດ້ວຍສຽງ", "Accés per veu"] },
    Tool { link: r"System Tools\Command Prompt.lnk", labels: ["Command Prompt", "Командная строка", "コマンド プロンプト", "Prompt de Comando", "命令提示符", "Příkazový řádek", "Símbolo del sistema", "Eingabeaufforderung", "Invite de commandes", "Komut İstemi", "命令提示字元", "명령 프롬프트", "Командний рядок", "موجه الأوامر", "Wiersz polecenia", "Command Prompt", "Opdrachtprompt", "Prompt dei comandi", "ໜ້າຕ່າງຄຳສັ່ງ", "Indicador d'ordres"] },
    Tool { link: r"System Tools\Control Panel.lnk", labels: ["Control Panel", "Панель управления", "コントロール パネル", "Painel de Controle", "控制面板", "Ovládací panely", "Panel de control", "Systemsteuerung", "Panneau de configuration", "Denetim Masası", "控制台", "제어판", "Панель керування", "لوحة التحكم", "Panel sterowania", "Panel Kontrol", "Configuratiescherm", "Pannello di controllo", "ແຜງຄວບຄຸມ", "Tauler de control"] },
    Tool { link: r"System Tools\Run.lnk", labels: ["Run", "Выполнить", "ファイル名を指定して実行", "Executar", "运行", "Spustit", "Ejecutar", "Ausführen", "Exécuter", "Çalıştır", "執行", "실행", "Виконати", "تشغيل", "Uruchom", "Jalankan", "Uitvoeren", "Esegui", "ລັນ", "Executa"] },
    Tool { link: r"Accessories\Remote Desktop Connection.lnk", labels: ["Remote Desktop Connection", "Подключение к удаленному рабочему столу", "リモート デスクトップ接続", "Conexão de Área de Trabalho Remota", "远程桌面连接", "Připojení ke vzdálené ploše", "Conexión a Escritorio remoto", "Remotedesktopverbindung", "Connexion Bureau à distance", "Uzak Masaüstü Bağlantısı", "遠端桌面連線", "원격 데스크톱 연결", "Підключення до віддаленого робочого стола", "الاتصال بسطح المكتب البعيد", "Podłączanie pulpitu zdalnego", "Koneksi Desktop Jarak Jauh", "Verbinding met extern bureaublad", "Connessione Desktop remoto", "ການເຊື່ອມຕໍ່ເດັສທັອບໄລຍະໄກ", "Connexió a escriptori remot"] },
    Tool { link: r"Accessories\Steps Recorder.lnk", labels: ["Steps Recorder", "Средство записи действий", "ステップ記録ツール", "Gravador de Passos", "步骤记录器", "Záznam postupu", "Grabación de acciones de usuario", "Schrittaufzeichnung", "Enregistreur d’actions", "Adım Kaydedicisi", "步驟收錄程式", "단계 레코더", "Засіб записування дій", "مسجل الخطوات", "Rejestrator kroków", "Perekam Langkah", "Stappenbeschrijving", "Registrazione azioni utente", "ຕົວບັນທຶກຂັ້ນຕອນ", "Gravador de passos"] },
    Tool { link: r"Accessories\System Tools\Character Map.lnk", labels: ["Character Map", "Таблица символов", "文字コード表", "Mapa de Caracteres", "字符映射表", "Mapa znaků", "Mapa de caracteres", "Zeichentabelle", "Table des caractères", "Karakter Eşlem", "字元對應表", "문자표", "Таблиця символів", "مخطط توزيع الأحرف", "Tablica znaków", "Peta Karakter", "Speciale tekens", "Mappa caratteri", "ແຜນຜັງຕົວອັກສອນ", "Mapa de caràcters"] },
    Tool { link: r"Administrative Tools\Component Services.lnk", labels: ["Component Services", "Службы компонентов", "コンポーネント サービス", "Serviços de Componentes", "组件服务", "Služby komponent", "Servicios de componentes", "Komponentendienste", "Services de composants", "Bileşen Hizmetleri", "元件服務", "구성 요소 서비스", "Служби компонентів", "خدمات المكونات", "Usługi składowe", "Layanan Komponen", "Component Services", "Servizi componenti", "ບໍລິການສ່ວນປະກອບ", "Serveis de components"] },
    Tool { link: r"Administrative Tools\Computer Management.lnk", labels: ["Computer Management", "Управление компьютером", "コンピューターの管理", "Gerenciamento do Computador", "计算机管理", "Správa počítače", "Administración de equipos", "Computerverwaltung", "Gestion de l’ordinateur", "Bilgisayar Yönetimi", "電腦管理", "컴퓨터 관리", "Керування комп’ютером", "إدارة الكمبيوتر", "Zarządzanie komputerem", "Manajemen Komputer", "Computerbeheer", "Gestione computer", "ການຈັດການຄອມພິວເຕີ", "Gestió de l’ordinador"] },
    Tool { link: r"Administrative Tools\dfrgui.lnk", labels: ["Defragment and Optimize Drives", "Оптимизация дисков", "ドライブのデフラグと最適化", "Desfragmentar e Otimizar Unidades", "碎片整理和优化驱动器", "Defragmentace a optimalizace jednotek", "Desfragmentar y optimizar unidades", "Laufwerke defragmentieren und optimieren", "Défragmenter et optimiser les lecteurs", "Sürücüleri Birleştir ve İyileştir", "重組並最佳化磁碟機", "드라이브 조각 모음 및 최적화", "Дефрагментація та оптимізація дисків", "إلغاء تجزئة محركات الأقراص وتحسينها", "Defragmentacja i optymalizacja dysków", "Defragmentasi dan Optimalkan Drive", "Stations defragmenteren en optimaliseren", "Deframmenta e ottimizza unità", "ຈັດລຽງຂໍ້ມູນ ແລະ ປັບແຕ່ງໄດຣຟ໌", "Desfragmenta i optimitza les unitats"] },
    Tool { link: r"Administrative Tools\Disk Cleanup.lnk", labels: ["Disk Cleanup", "Очистка диска", "ディスク クリーンアップ", "Limpeza de Disco", "磁盘清理", "Vyčištění disku", "Liberador de espacio en disco", "Datenträgerbereinigung", "Nettoyage de disque", "Disk Temizleme", "磁碟清理", "디스크 정리", "Очищення диска", "تنظيف القرص", "Oczyszczanie dysku", "Pembersihan Disk", "Schijfopruiming", "Pulizia disco", "ລ້າງດິສກ໌", "Neteja de discs"] },
    Tool { link: r"Administrative Tools\Event Viewer.lnk", labels: ["Event Viewer", "Просмотр событий", "イベント ビューアー", "Visualizador de Eventos", "事件查看器", "Prohlížeč událostí", "Visor de eventos", "Ereignisanzeige", "Observateur d’événements", "Olay Görüntüleyicisi", "事件檢視器", "이벤트 뷰어", "Перегляд подій", "عارض الأحداث", "Podgląd zdarzeń", "Penampil Peristiwa", "Logboeken", "Visualizzatore eventi", "ຕົວເບິ່ງເຫດການ", "Visor d’esdeveniments"] },
    Tool { link: r"Administrative Tools\iSCSI Initiator.lnk", labels: ["iSCSI Initiator", "Инициатор iSCSI", "iSCSI イニシエーター", "Iniciador iSCSI", "iSCSI 发起程序", "Iniciátor iSCSI", "Iniciador iSCSI", "iSCSI-Initiator", "Initiateur iSCSI", "iSCSI Başlatıcısı", "iSCSI 啟動器", "iSCSI 초기자", "Ініціатор iSCSI", "بادئ iSCSI", "Inicjator iSCSI", "Inisiator iSCSI", "iSCSI-initiator", "Iniziatore iSCSI", "ຕົວເລີ່ມຕົ້ນ iSCSI", "Iniciador iSCSI"] },
    Tool { link: r"Administrative Tools\Memory Diagnostics Tool.lnk", labels: ["Windows Memory Diagnostic", "Средство проверки памяти Windows", "Windows メモリ診断", "Diagnóstico de Memória do Windows", "Windows 内存诊断", "Diagnostika paměti Windows", "Diagnóstico de memoria de Windows", "Windows-Speicherdiagnose", "Diagnostic de mémoire Windows", "Windows Bellek Tanılama", "Windows 記憶體診斷", "Windows 메모리 진단", "Діагностика пам’яті Windows", "تشخيص ذاكرة Windows", "Diagnostyka pamięci systemu Windows", "Diagnostik Memori Windows", "Windows Geheugencontrole", "Diagnostica memoria Windows", "ການວິນິດໄສໜ່ວຍຄວາມຈຳ Windows", "Diagnòstic de memòria de Windows"] },
    Tool { link: r"Administrative Tools\ODBC Data Sources (32-bit).lnk", labels: ["ODBC Data Sources (32-bit)", "Источники данных ODBC (32-разрядные)", "ODBC データ ソース (32 ビット)", "Fontes de Dados ODBC (32 bits)", "ODBC 数据源 (32 位)", "Zdroje dat ODBC (32bitové)", "Orígenes de datos ODBC (32 bits)", "ODBC-Datenquellen (32-Bit)", "Sources de données ODBC (32 bits)", "ODBC Veri Kaynakları (32 bit)", "ODBC 資料來源 (32 位元)", "ODBC 데이터 원본(32비트)", "Джерела даних ODBC (32-розрядні)", "مصادر بيانات ODBC (32 بت)", "Źródła danych ODBC (32-bitowe)", "Sumber Data ODBC (32-bit)", "ODBC-gegevensbronnen (32-bits)", "Origini dati ODBC (32 bit)", "ແຫຼ່ງຂໍ້ມູນ ODBC (32-ບິດ)", "Orígens de dades ODBC (32 bits)"] },
    Tool { link: r"Administrative Tools\ODBC Data Sources (64-bit).lnk", labels: ["ODBC Data Sources (64-bit)", "Источники данных ODBC (64-разрядные)", "ODBC データ ソース (64 ビット)", "Fontes de Dados ODBC (64 bits)", "ODBC 数据源 (64 位)", "Zdroje dat ODBC (64bitové)", "Orígenes de datos ODBC (64 bits)", "ODBC-Datenquellen (64-Bit)", "Sources de données ODBC (64 bits)", "ODBC Veri Kaynakları (64 bit)", "ODBC 資料來源 (64 位元)", "ODBC 데이터 원본(64비트)", "Джерела даних ODBC (64-розрядні)", "مصادر بيانات ODBC (64 بت)", "Źródła danych ODBC (64-bitowe)", "Sumber Data ODBC (64-bit)", "ODBC-gegevensbronnen (64-bits)", "Origini dati ODBC (64 bit)", "ແຫຼ່ງຂໍ້ມູນ ODBC (64-ບິດ)", "Orígens de dades ODBC (64 bits)"] },
    Tool { link: r"Administrative Tools\Performance Monitor.lnk", labels: ["Performance Monitor", "Системный монитор", "パフォーマンス モニター", "Monitor de Desempenho", "性能监视器", "Sledování výkonu", "Monitor de rendimiento", "Leistungsüberwachung", "Analyseur de performances", "Performans İzleyicisi", "效能監視器", "성능 모니터", "Монітор продуктивності", "مراقب الأداء", "Monitor wydajności", "Monitor Performa", "Prestatiemeter", "Monitoraggio prestazioni", "ຕົວຕິດຕາມປະສິດທິພາບ", "Monitor de rendiment"] },
    Tool { link: r"Administrative Tools\Print Management.lnk", labels: ["Print Management", "Управление печатью", "印刷の管理", "Gerenciamento de Impressão", "打印管理", "Správa tisku", "Administración de impresión", "Druckverwaltung", "Gestion de l’impression", "Yazdırma Yönetimi", "列印管理", "인쇄 관리", "Керування друком", "إدارة الطباعة", "Zarządzanie drukowaniem", "Manajemen Pencetakan", "Afdrukbeheer", "Gestione stampa", "ການຈັດການການພິມ", "Gestió de la impressió"] },
    Tool { link: r"Administrative Tools\RecoveryDrive.lnk", labels: ["Recovery Drive", "Диск восстановления", "回復ドライブ", "Unidade de Recuperação", "恢复驱动器", "Jednotka pro obnovení", "Unidad de recuperación", "Wiederherstellungslaufwerk", "Lecteur de récupération", "Kurtarma Sürücüsü", "修復磁碟機", "복구 드라이브", "Диск відновлення", "محرك أقراص الاسترداد", "Dysk odzyskiwania", "Drive Pemulihan", "Herstelstation", "Unità di ripristino", "ໄດຣຟ໌ກູ້ຄືນລະບົບ", "Unitat de recuperació"] },
    Tool { link: r"Administrative Tools\Registry Editor.lnk", labels: ["Registry Editor", "Редактор реестра", "レジストリ エディター", "Editor do Registro", "注册表编辑器", "Editor registru", "Editor del Registro", "Registrierungs-Editor", "Éditeur du Registre", "Kayıt Defteri Düzenleyicisi", "登錄編輯程式", "레지스트리 편집기", "Редактор реєстру", "محرر التسجيل", "Edytor rejestru", "Editor Registri", "Register-editor", "Editor del Registro di sistema", "ຕົວແກ້ໄຂ Registry", "Editor del registre"] },
    Tool { link: r"Administrative Tools\Resource Monitor.lnk", labels: ["Resource Monitor", "Монитор ресурсов", "リソース モニター", "Monitor de Recursos", "资源监视器", "Sledování prostředků", "Monitor de recursos", "Ressourcenmonitor", "Moniteur de ressources", "Kaynak İzleyicisi", "資源監視器", "리소스 모니터", "Монітор ресурсів", "مراقب الموارد", "Monitor zasobów", "Monitor Sumber Daya", "Broncontrole", "Monitoraggio risorse", "ຕົວຕິດຕາມຊັບພະຍາກອນ", "Monitor de recursos"] },
    Tool { link: r"Administrative Tools\Security Configuration Management.lnk", labels: ["Local Security Policy", "Локальная политика безопасности", "ローカル セキュリティ ポリシー", "Política de Segurança Local", "本地安全策略", "Místní zásady zabezpečení", "Directiva de seguridad local", "Lokale Sicherheitsrichtlinie", "Stratégie de sécurité locale", "Yerel Güvenlik İlkesi", "本機安全性原則", "로컬 보안 정책", "Локальна політика безпеки", "نهج الأمان المحلي", "Zasady zabezpieczeń lokalnych", "Kebijakan Keamanan Lokal", "Lokaal beveiligingsbeleid", "Criteri di sicurezza locali", "ນະໂຍບາຍຄວາມປອດໄພທ້ອງຖິ່ນ", "Política de seguretat local"] },
    Tool { link: r"Administrative Tools\services.lnk", labels: ["Services", "Службы", "サービス", "Serviços", "服务", "Služby", "Servicios", "Dienste", "Services", "Hizmetler", "服務", "서비스", "Служби", "الخدمات", "Usługi", "Layanan", "Services", "Servizi", "ບໍລິການ", "Serveis"] },
    Tool { link: r"Administrative Tools\System Configuration.lnk", labels: ["System Configuration", "Конфигурация системы", "システム構成", "Configuração do Sistema", "系统配置", "Konfigurace systému", "Configuración del sistema", "Systemkonfiguration", "Configuration du système", "Sistem Yapılandırması", "系統設定", "시스템 구성", "Конфігурація системи", "تكوين النظام", "Konfiguracja systemu", "Konfigurasi Sistem", "Systeemconfiguratie", "Configurazione di sistema", "ການຕັ້ງຄ່າລະບົບ", "Configuració del sistema"] },
    Tool { link: r"Administrative Tools\System Information.lnk", labels: ["System Information", "Сведения о системе", "システム情報", "Informações do Sistema", "系统信息", "Systémové informace", "Información del sistema", "Systeminformationen", "Informations système", "Sistem Bilgisi", "系統資訊", "시스템 정보", "Відомості про систему", "معلومات النظام", "Informacje o systemie", "Informasi Sistem", "Systeeminformatie", "System Information", "ຂໍ້ມູນລະບົບ", "Informació del sistema"] },
    Tool { link: r"Administrative Tools\Task Scheduler.lnk", labels: ["Task Scheduler", "Планировщик заданий", "タスク スケジューラ", "Agendador de Tarefas", "任务计划程序", "Plánovač úloh", "Programador de tareas", "Aufgabenplanung", "Planificateur de tâches", "Görev Zamanlayıcı", "工作排程器", "작업 스케줄러", "Планувальник завдань", "برنامج جدولة المهام", "Harmonogram zadań", "Penjadwal Tugas", "Taakplanner", "Utilità di pianificazione", "ຕົວຈັດຕາຕະລາງວຽກ", "Programador de tasques"] },
    Tool { link: r"Administrative Tools\Windows Defender Firewall with Advanced Security.lnk", labels: ["Windows Defender Firewall with Advanced Security", "Брандмауэр Защитника Windows в режиме повышенной безопасности", "セキュリティが強化された Windows Defender ファイアウォール", "Firewall do Windows Defender com Segurança Avançada", "高级安全 Windows Defender 防火墙", "Brána Windows Defender Firewall s pokročilým zabezpečením", "Firewall de Windows Defender con seguridad avanzada", "Windows Defender Firewall mit erweiterter Sicherheit", "Pare-feu Windows Defender avec fonctions avancées de sécurité", "Gelişmiş Güvenlik Özellikli Windows Defender Güvenlik Duvarı", "具有進階安全性的 Windows Defender 防火牆", "고급 보안이 포함된 Windows Defender 방화벽", "Брандмауер Windows Defender у режимі підвищеної безпеки", "جدار حماية Windows Defender مع الأمان المتقدم", "Zapora Windows Defender z zabezpieczeniami zaawansowanymi", "Windows Defender Firewall dengan Keamanan Tingkat Lanjut", "Windows Defender Firewall met geavanceerde beveiliging", "Windows Defender Firewall con sicurezza avanzata", "ໄຟຣ໌ວອລ Windows Defender ທີ່ມີຄວາມປອດໄພຂັ້ນສູງ", "Tallafoc de Windows Defender amb seguretat avançada"] },
    Tool { link: r"System Tools\Task Manager.lnk", labels: ["Task Manager", "Диспетчер задач", "タスク マネージャー", "Gerenciador de Tarefas", "任务管理器", "Správce úloh", "Administrador de tareas", "Task-Manager", "Gestionnaire des tâches", "Görev Yöneticisi", "工作管理員", "작업 관리자", "Диспетчер завдань", "إدارة المهام", "Menedżer zadań", "Pengelola Tugas", "Taakbeheer", "Gestione attività", "ຕົວຈັດການວຽກ", "Administrador de tasques"] },
];

static ROOTS: LazyLock<Vec<String>> = LazyLock::new(own_start_menus);

fn tool(path: &str) -> Option<&'static Tool> {
    if !path.get(path.len().checked_sub(4)?..)?.eq_ignore_ascii_case(".lnk") {
        return None;
    }
    let folded = path.to_lowercase();
    let relative = ROOTS.iter().find_map(|root| folded.strip_prefix(root))?;
    TOOLS.iter().find(|entry| relative.eq_ignore_ascii_case(entry.link))
}

pub fn system_label(path: &str, lang: Lang) -> Option<&'static str> {
    tool(path).map(|t| t.labels[lang as usize])
}

fn aliases(t: &Tool, lang: Lang) -> String {
    let mut terms = String::new();
    for l in [Lang::En, Lang::ZhTw, Lang::Zh, lang] {
        let label = t.labels[l as usize];
        if !terms.split('\n').any(|s| s == label) {
            terms.push_str(label);
            terms.push('\n');
        }
    }
    if t.labels[0] == "Command Prompt" {
        terms.push_str("cmd");
    }
    terms.to_lowercase()
}

/// Extra search names for Windows Settings (an AppsFolder app, not a Start menu `.lnk`).
const NATIVE_SETTINGS_ALIASES: &str = "settings\nsystem settings\nwindows settings\npengaturan\npengaturan sistem\npengaturan windows\ninstellingen\nsysteeminstellingen\nwindows-instellingen\nimpostazioni\nimpostazioni di sistema\nimpostazioni di windows\n设置\n系统设置\nwindows 设置\n設定\n系統設定\nconfiguració\nconfiguració de windows\nconfiguració del sistema";

/// Whether a lower-case query exactly matches a Windows Settings alias for `lang`.
pub fn is_native_settings_alias(lower_q: &str, lang: Lang) -> bool {
    let aliases: &[&str] = match lang {
        Lang::En => &["settings", "system settings", "windows settings"],
        Lang::Zh => &["设置", "系统设置", "windows 设置"],
        Lang::ZhTw => &["設定", "系統設定", "windows 設定"],
        Lang::Id => &["pengaturan", "pengaturan sistem", "pengaturan windows"],
        Lang::Nl => &["instellingen", "systeeminstellingen", "windows-instellingen"],
        Lang::It => &["impostazioni", "impostazioni di sistema", "impostazioni di windows"],
        Lang::Ca => &["configuració", "configuració de windows", "configuració del sistema"],
        _ => &[],
    };
    aliases.contains(&lower_q)
}

/// Computed once when building Start, never from the paint or keypress handler.
pub fn system_aliases(path: &str) -> Option<String> {
    if crate::settings::is_native_settings_app(path) {
        return Some(NATIVE_SETTINGS_ALIASES.to_string());
    }
    tool(path).map(|t| aliases(t, crate::lang()))
}

fn search_names(lang: Lang) -> &'static [String] {
    use std::sync::OnceLock;
    static NAMES: [OnceLock<Vec<String>>; 20] = [const { OnceLock::new() }; 20];
    NAMES[lang as usize].get_or_init(|| TOOLS.iter().map(|t| aliases(t, lang)).collect())
}

/// Only probe a matching link on the launcher search worker. Do not launch via a translated string.
pub fn include_system_links(found: &mut Vec<String>, q: &str) {
    let lower = q.to_lowercase();
    let query = Query::new(&lower);
    if query.terms.is_empty() { return; }
    let lang = crate::lang();
    for (t, names) in TOOLS.iter().zip(search_names(lang)) {
        if score_query(names, "", &query).is_none() { continue; }
        for root in ROOTS.iter() {
            let p = format!("{root}{}", t.link);
            if found.iter().any(|s| s.eq_ignore_ascii_case(&p)) { break; }
            if std::path::Path::new(&p).is_file() {
                found.push(p);
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_link_has_searchable_names_in_each_language() {
        assert_eq!(TOOLS.len(), 34);
        for t in TOOLS {
            let path = format!("{}{}", ROOTS[0], t.link);
            let mut lang = Lang::En;
            for _ in 0..20 {
                let label = system_label(&path, lang).unwrap();
                assert!(!label.is_empty());
                let names = aliases(t, lang);
                for q in [label, t.labels[0], t.labels[10], t.labels[4]] {
                    let lower = q.to_lowercase();
                    assert!(score_query(&names, "", &Query::new(&lower)).is_some(), "{q}");
                }
                lang = lang.next();
            }
            assert_eq!(lang, Lang::En);
        }
    }
    #[test]
    fn native_settings_aliases_match_system_settings_queries() {
        let path = format!(r"shell:AppsFolder\{}", crate::settings::NATIVE_SETTINGS_AUMID);
        let names = system_aliases(&path).expect("native settings aliases");
        for q in ["settings", "system settings", "windows settings", "设置", "系统设置", "windows 设置", "設定", "系統設定", "configuració", "configuració de windows", "configuració del sistema"] {
            assert!(score_query(&names, "", &Query::new(q)).is_some(), "{q}");
        }
        assert!(is_native_settings_alias("system settings", Lang::En));
        assert!(is_native_settings_alias("系统设置", Lang::Zh));
        assert!(is_native_settings_alias("系統設定", Lang::ZhTw));
        assert!(is_native_settings_alias("configuració", Lang::Ca));
        assert!(is_native_settings_alias("configuració de windows", Lang::Ca));
        assert!(is_native_settings_alias("configuració del sistema", Lang::Ca));
        assert!(!is_native_settings_alias("系统设置", Lang::En));
        assert!(!is_native_settings_alias("system settings", Lang::Zh));
        for bad in ["", " ", "s", "dow", "系", "统", "Settings", "calculator"] {
            assert!(!is_native_settings_alias(bad, Lang::En), "{bad:?}");
            assert!(!is_native_settings_alias(bad, Lang::Zh), "{bad:?}");
        }
    }
}
