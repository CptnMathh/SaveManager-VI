// SaveManager — traductions.
//
// Chaque clé porte ses 7 traductions dans l'ordre fr, en, es, de, it,
// pt, ru : le compilateur refuse une clé à laquelle il manquerait une
// langue. La langue par défaut est celle du système.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Fr = 0,
    En = 1,
    Es = 2,
    De = 3,
    It = 4,
    Pt = 5,
    Ru = 6,
}

pub const ALL_LANGS: [Lang; 7] = [
    Lang::Fr,
    Lang::En,
    Lang::Es,
    Lang::De,
    Lang::It,
    Lang::Pt,
    Lang::Ru,
];

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
            Lang::Es => "es",
            Lang::De => "de",
            Lang::It => "it",
            Lang::Pt => "pt",
            Lang::Ru => "ru",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Fr => "Français",
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::De => "Deutsch",
            Lang::It => "Italiano",
            Lang::Pt => "Português",
            Lang::Ru => "Русский",
        }
    }

    /// « fr », « fr-FR », « fr_CA »… → la langue correspondante.
    pub fn from_code(code: &str) -> Option<Lang> {
        let primary = code
            .split(['-', '_', '.'])
            .next()?
            .trim()
            .to_ascii_lowercase();
        ALL_LANGS.iter().copied().find(|l| l.code() == primary)
    }

    /// La langue du système, anglais si elle n'est pas prise en charge.
    pub fn detect_system() -> Lang {
        sys_locale::get_locale()
            .and_then(|c| Lang::from_code(&c))
            .unwrap_or(Lang::En)
    }

    /// Résout le réglage de l'utilisateur : « auto » (ou vide, ou
    /// inconnu) suit le système.
    pub fn resolve(setting: &str) -> Lang {
        if setting.eq_ignore_ascii_case("auto") || setting.is_empty() {
            return Lang::detect_system();
        }
        Lang::from_code(setting).unwrap_or_else(Lang::detect_system)
    }
}

macro_rules! strings {
    ($($key:ident => [$fr:expr, $en:expr, $es:expr, $de:expr, $it:expr, $pt:expr, $ru:expr]),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Key { $($key),* }

        pub const ALL_KEYS: &[Key] = &[$(Key::$key),*];

        fn table(key: Key) -> [&'static str; 7] {
            match key {
                $(Key::$key => [$fr, $en, $es, $de, $it, $pt, $ru]),*
            }
        }
    };
}

strings! {
    Subtitle => [
        "Gestionnaire de sauvegardes",
        "Switch saves, lose nothing",
        "Gestor de partidas",
        "Spielstand-Manager",
        "Gestore dei salvataggi",
        "Gerenciador de saves",
        "Менеджер сохранений"
    ],
    TabSaves => ["Sauvegardes", "Saves", "Partidas", "Spielstände", "Salvataggi", "Saves", "Сохранения"],
    TabSettings => ["Options", "Settings", "Opciones", "Einstellungen", "Impostazioni", "Opções", "Настройки"],
    ActiveSave => [
        "Sauvegarde active", "Active save", "Partida activa", "Aktiver Spielstand",
        "Salvataggio attivo", "Save ativo", "Активное сохранение"
    ],
    FilesInfo => [
        "{0} fichier(s) · {1}", "{0} file(s) · {1}", "{0} archivo(s) · {1}",
        "{0} Datei(en) · {1}", "{0} file · {1}", "{0} arquivo(s) · {1}", "{0} файл(ов) · {1}"
    ],
    ActiveEmpty => [
        "Aucune sauvegarde à l'emplacement actif",
        "No save at the active location",
        "No hay ninguna partida en la ubicación activa",
        "Kein Spielstand am aktiven Speicherort",
        "Nessun salvataggio nella posizione attiva",
        "Nenhum save no local ativo",
        "В активной папке нет сохранений"
    ],
    ActiveMissing => [
        "Dossier introuvable — vérifie les options",
        "Folder not found — check the settings",
        "Carpeta no encontrada: revisa las opciones",
        "Ordner nicht gefunden – bitte Einstellungen prüfen",
        "Cartella non trovata: controlla le impostazioni",
        "Pasta não encontrada — verifique as opções",
        "Папка не найдена — проверьте настройки"
    ],
    BtnBackupNow => [
        "Archiver la save actuelle", "Archive current save", "Archivar partida actual",
        "Aktuellen Stand archivieren", "Archivia salvataggio attuale", "Arquivar save atual",
        "Архивировать текущее"
    ],
    BtnImport => [
        "Ajouter un .zip", "Add a .zip", "Añadir un .zip", ".zip hinzufügen",
        "Aggiungi un .zip", "Adicionar um .zip", "Добавить .zip"
    ],
    BtnRefresh => ["Actualiser", "Refresh", "Actualizar", "Aktualisieren", "Aggiorna", "Atualizar", "Обновить"],
    BtnLoad => ["CHARGER", "LOAD", "CARGAR", "LADEN", "CARICA", "CARREGAR", "ЗАГРУЗИТЬ"],
    BtnOpen => ["Ouvrir", "Open", "Abrir", "Öffnen", "Apri", "Abrir", "Открыть"],
    SectionList => [
        "Saves disponibles", "Available saves", "Partidas disponibles", "Verfügbare Spielstände",
        "Salvataggi disponibili", "Saves disponíveis", "Доступные сохранения"
    ],
    ListEmpty => [
        "Aucun .zip pour l'instant. Dépose tes saves dans SaveManager\\Saves ou utilise « Ajouter un .zip ».",
        "No .zip yet. Drop your saves in SaveManager\\Saves or use \"Add a .zip\".",
        "Aún no hay ningún .zip. Deja tus partidas en SaveManager\\Saves o usa «Añadir un .zip».",
        "Noch keine .zip-Datei. Lege deine Spielstände in SaveManager\\Saves ab oder nutze „.zip hinzufügen“.",
        "Ancora nessun .zip. Metti i tuoi salvataggi in SaveManager\\Saves o usa «Aggiungi un .zip».",
        "Ainda não há nenhum .zip. Coloque seus saves em SaveManager\\Saves ou use \"Adicionar um .zip\".",
        "Пока нет ни одного .zip. Положите сохранения в SaveManager\\Saves или нажмите «Добавить .zip»."
    ],
    InvalidZip => ["ILLISIBLE", "UNREADABLE", "ILEGIBLE", "UNLESBAR", "ILLEGGIBILE", "ILEGÍVEL", "НЕЧИТАЕМЫЙ"],
    WelcomeTitle => [
        "BIENVENUE", "WELCOME", "BIENVENIDO", "WILLKOMMEN", "BENVENUTO", "BEM-VINDO", "ДОБРО ПОЖАЛОВАТЬ"
    ],
    WelcomeIntro => [
        "Indique où se trouvent les saves du jeu. Un dossier SaveManager sera créé juste à côté, avec deux dossiers : Saves (tes saves, en .zip) et Current (les anciennes versions). Tu pourras tout modifier plus tard dans les options.",
        "Tell me where the game's saves are. A SaveManager folder will be created right next to them, with two folders: Saves (your saves, as .zip) and Current (old versions). You can change everything later in the settings.",
        "Indica dónde están las partidas del juego. Se creará una carpeta SaveManager justo al lado, con dos carpetas: Saves (tus partidas, en .zip) y Current (versiones anteriores). Podrás cambiarlo todo más tarde en las opciones.",
        "Gib an, wo die Spielstände des Spiels liegen. Direkt daneben wird ein Ordner SaveManager mit zwei Ordnern angelegt: Saves (deine Spielstände als .zip) und Current (ältere Versionen). Alles lässt sich später in den Einstellungen ändern.",
        "Indica dove si trovano i salvataggi del gioco. Accanto verrà creata una cartella SaveManager con due cartelle: Saves (i tuoi salvataggi in .zip) e Current (versioni precedenti). Potrai cambiare tutto più tardi nelle impostazioni.",
        "Indique onde estão os saves do jogo. Uma pasta SaveManager será criada ao lado, com duas pastas: Saves (seus saves em .zip) e Current (versões antigas). Você pode mudar tudo depois nas opções.",
        "Укажите, где находятся сохранения игры. Рядом будет создана папка SaveManager с двумя папками: Saves (ваши сохранения в .zip) и Current (старые версии). Всё можно изменить позже в настройках."
    ],
    SettingsTitle => ["OPTIONS", "SETTINGS", "OPCIONES", "EINSTELLUNGEN", "IMPOSTAZIONI", "OPÇÕES", "НАСТРОЙКИ"],
    LblSavePath => [
        "Emplacement des saves du jeu", "Game save location", "Ubicación de las partidas del juego",
        "Speicherort der Spielstände", "Posizione dei salvataggi del gioco", "Local dos saves do jogo",
        "Папка сохранений игры"
    ],
    HintSavePath => [
        "Le dossier que le jeu lit réellement (ex. …\\7952987A\\saves)",
        "The folder the game actually reads (e.g. …\\7952987A\\saves)",
        "La carpeta que el juego lee realmente (p. ej. …\\7952987A\\saves)",
        "Der Ordner, den das Spiel tatsächlich liest (z. B. …\\7952987A\\saves)",
        "La cartella che il gioco legge davvero (es. …\\7952987A\\saves)",
        "A pasta que o jogo realmente lê (ex.: …\\7952987A\\saves)",
        "Папка, которую читает игра (напр. …\\7952987A\\saves)"
    ],
    LblManager => [
        "Dossier SaveManager (créé automatiquement)", "SaveManager folder (created automatically)",
        "Carpeta SaveManager (creada automáticamente)", "SaveManager-Ordner (automatisch erstellt)",
        "Cartella SaveManager (creata automaticamente)", "Pasta SaveManager (criada automaticamente)",
        "Папка SaveManager (создаётся автоматически)"
    ],
    LangAuto => [
        "Auto",
        "Auto",
        "Auto",
        "Auto",
        "Auto",
        "Auto",
        "Авто"
    ],
    Browse => ["Parcourir", "Browse", "Examinar", "Durchsuchen", "Sfoglia", "Procurar", "Обзор"],
    Detected => [
        "Emplacements détectés", "Detected locations", "Ubicaciones detectadas", "Erkannte Speicherorte",
        "Posizioni rilevate", "Locais detectados", "Найденные расположения"
    ],
    BtnSave => ["ENREGISTRER", "SAVE", "GUARDAR", "SPEICHERN", "SALVA", "SALVAR", "СОХРАНИТЬ"],
    BtnStart => ["COMMENCER", "GET STARTED", "EMPEZAR", "LOS GEHT'S", "INIZIA", "COMEÇAR", "НАЧАТЬ"],
    BtnCancel => ["Annuler", "Cancel", "Cancelar", "Abbrechen", "Annulla", "Cancelar", "Отмена"],
    SettingsSaved => [
        "Options enregistrées.", "Settings saved.", "Opciones guardadas.", "Einstellungen gespeichert.",
        "Impostazioni salvate.", "Opções salvas.", "Настройки сохранены."
    ],
    NeverDeleted => [
        "Rien n'est jamais supprimé : les saves remplacées et les anciennes versions sont rangées dans SaveManager\\Current.",
        "Nothing is ever deleted: replaced saves and old versions are kept in SaveManager\\Current.",
        "Nunca se elimina nada: las partidas reemplazadas y las versiones anteriores se guardan en SaveManager\\Current.",
        "Es wird nie etwas gelöscht: ersetzte Spielstände und ältere Versionen liegen in SaveManager\\Current.",
        "Non viene mai eliminato nulla: i salvataggi sostituiti e le versioni precedenti restano in SaveManager\\Current.",
        "Nada é apagado: saves substituídos e versões antigas ficam em SaveManager\\Current.",
        "Ничего не удаляется: заменённые сохранения и старые версии лежат в SaveManager\\Current."
    ],
    ConfirmTitle => [
        "CHANGER DE SAVE ?", "SWITCH SAVE?", "¿CAMBIAR DE PARTIDA?", "SPIELSTAND WECHSELN?",
        "CAMBIARE SALVATAGGIO?", "TROCAR DE SAVE?", "СМЕНИТЬ СОХРАНЕНИЕ?"
    ],
    ConfirmBody => [
        "« {0} » va devenir la save active. La save actuelle est d'abord archivée : elle n'est jamais écrasée ni supprimée. Le jeu doit être fermé.",
        "\"{0}\" will become the active save. The current save is archived first: it is never overwritten or deleted. The game must be closed.",
        "«{0}» pasará a ser la partida activa. La partida actual se archiva primero: nunca se sobrescribe ni se elimina. El juego debe estar cerrado.",
        "„{0}“ wird der aktive Spielstand. Der aktuelle Spielstand wird zuerst archiviert: Er wird nie überschrieben oder gelöscht. Das Spiel muss geschlossen sein.",
        "«{0}» diventerà il salvataggio attivo. Quello attuale viene prima archiviato: non viene mai sovrascritto né eliminato. Il gioco deve essere chiuso.",
        "\"{0}\" vai se tornar o save ativo. O save atual é arquivado primeiro: nunca é sobrescrito nem apagado. O jogo precisa estar fechado.",
        "«{0}» станет активным сохранением. Текущее сначала архивируется: оно никогда не перезаписывается и не удаляется. Игра должна быть закрыта."
    ],
    Working => [
        "Opération en cours…", "Working…", "Operación en curso…", "Vorgang läuft…",
        "Operazione in corso…", "Operação em andamento…", "Выполняется…"
    ],
    StepCheck => [
        "Vérification de l'archive…", "Checking the archive…", "Comprobando el archivo…",
        "Archiv wird geprüft…", "Verifica dell'archivio…", "Verificando o arquivo…", "Проверка архива…"
    ],
    StepLock => [
        "Vérification que le jeu est fermé…", "Checking that the game is closed…",
        "Comprobando que el juego está cerrado…", "Prüfe, ob das Spiel geschlossen ist…",
        "Controllo che il gioco sia chiuso…", "Verificando se o jogo está fechado…",
        "Проверка, что игра закрыта…"
    ],
    StepArchive => [
        "Archivage de la save actuelle…", "Archiving the current save…", "Archivando la partida actual…",
        "Aktueller Spielstand wird archiviert…", "Archiviazione del salvataggio attuale…",
        "Arquivando o save atual…", "Архивация текущего сохранения…"
    ],
    StepExtract => [
        "Extraction de la nouvelle save…", "Extracting the new save…", "Extrayendo la nueva partida…",
        "Neuer Spielstand wird entpackt…", "Estrazione del nuovo salvataggio…",
        "Extraindo o novo save…", "Распаковка нового сохранения…"
    ],
    StepSwap => [
        "Mise en place…", "Putting it in place…", "Colocando la partida…", "Wird eingesetzt…",
        "Sostituzione in corso…", "Colocando no lugar…", "Установка…"
    ],
    OkLoaded => [
        "« {0} » chargée. L'emplacement actif était vide.",
        "\"{0}\" loaded. The active location was empty.",
        "«{0}» cargada. La ubicación activa estaba vacía.",
        "„{0}“ geladen. Der aktive Speicherort war leer.",
        "«{0}» caricato. La posizione attiva era vuota.",
        "\"{0}\" carregado. O local ativo estava vazio.",
        "«{0}» загружено. Активная папка была пустой."
    ],
    OkLoadedArchived => [
        "« {0} » chargée. L'ancienne save est archivée dans « {1} » (dossier Current).",
        "\"{0}\" loaded. The old save is archived as \"{1}\" (Current folder).",
        "«{0}» cargada. La partida anterior está archivada como «{1}» (carpeta Current).",
        "„{0}“ geladen. Der alte Spielstand ist als „{1}“ archiviert (Ordner Current).",
        "«{0}» caricato. Il vecchio salvataggio è archiviato come «{1}» (cartella Current).",
        "\"{0}\" carregado. O save antigo foi arquivado como \"{1}\" (pasta Current).",
        "«{0}» загружено. Старое сохранение архивировано как «{1}» (папка Current)."
    ],
    OkBackup => [
        "Save archivée : « {0} ».", "Save archived: \"{0}\".", "Partida archivada: «{0}».",
        "Spielstand archiviert: „{0}“.", "Salvataggio archiviato: «{0}».", "Save arquivado: \"{0}\".",
        "Сохранение архивировано: «{0}»."
    ],
    OkImport => [
        "« {0} » ajouté à la bibliothèque.", "\"{0}\" added to the library.",
        "«{0}» añadido a la biblioteca.", "„{0}“ zur Bibliothek hinzugefügt.",
        "«{0}» aggiunto alla libreria.", "\"{0}\" adicionado à biblioteca.",
        "«{0}» добавлено в библиотеку."
    ],
    ErrZipInvalid => [
        "Archive invalide ou corrompue ({0}). Rien n'a été modifié.",
        "Invalid or corrupted archive ({0}). Nothing was changed.",
        "Archivo no válido o dañado ({0}). No se modificó nada.",
        "Ungültiges oder beschädigtes Archiv ({0}). Es wurde nichts geändert.",
        "Archivio non valido o danneggiato ({0}). Non è stato modificato nulla.",
        "Arquivo inválido ou corrompido ({0}). Nada foi alterado.",
        "Архив недействителен или повреждён ({0}). Ничего не изменено."
    ],
    ErrGameRunning => [
        "Changement refusé : {0} fichier(s) sont verrouillés, le jeu semble ouvert. Ferme-le puis réessaie. Rien n'a été modifié.",
        "Switch refused: {0} file(s) are locked, the game seems to be running. Close it and try again. Nothing was changed.",
        "Cambio rechazado: {0} archivo(s) están bloqueados, el juego parece estar abierto. Ciérralo e inténtalo de nuevo. No se modificó nada.",
        "Wechsel abgelehnt: {0} Datei(en) sind gesperrt, das Spiel läuft anscheinend. Schließe es und versuche es erneut. Es wurde nichts geändert.",
        "Cambio rifiutato: {0} file sono bloccati, il gioco sembra in esecuzione. Chiudilo e riprova. Non è stato modificato nulla.",
        "Troca recusada: {0} arquivo(s) estão bloqueados, o jogo parece estar aberto. Feche-o e tente de novo. Nada foi alterado.",
        "Смена отклонена: заблокировано файлов — {0}, игра, похоже, запущена. Закройте её и повторите. Ничего не изменено."
    ],
    ErrBackup => [
        "Archivage de sécurité impossible : {0}. Rien n'a été modifié.",
        "Safety archive failed: {0}. Nothing was changed.",
        "No se pudo crear el archivo de seguridad: {0}. No se modificó nada.",
        "Sicherheitsarchiv fehlgeschlagen: {0}. Es wurde nichts geändert.",
        "Archiviazione di sicurezza non riuscita: {0}. Non è stato modificato nulla.",
        "Falha no arquivamento de segurança: {0}. Nada foi alterado.",
        "Не удалось создать резервный архив: {0}. Ничего не изменено."
    ],
    ErrExtract => [
        "Extraction impossible : {0}. La save active n'a pas été touchée.",
        "Extraction failed: {0}. The active save was not touched.",
        "Error al extraer: {0}. La partida activa no se tocó.",
        "Entpacken fehlgeschlagen: {0}. Der aktive Spielstand wurde nicht angetastet.",
        "Estrazione non riuscita: {0}. Il salvataggio attivo non è stato toccato.",
        "Falha na extração: {0}. O save ativo não foi tocado.",
        "Ошибка распаковки: {0}. Активное сохранение не затронуто."
    ],
    ErrSwap => [
        "Mise en place impossible : {0}. L'ancienne save a été remise à sa place.",
        "Could not put the new save in place: {0}. The old save was restored.",
        "No se pudo colocar la nueva partida: {0}. La anterior fue restaurada.",
        "Einsetzen fehlgeschlagen: {0}. Der alte Spielstand wurde wiederhergestellt.",
        "Impossibile sostituire il salvataggio: {0}. Quello vecchio è stato ripristinato.",
        "Não foi possível colocar o novo save: {0}. O save antigo foi restaurado.",
        "Не удалось установить сохранение: {0}. Старое сохранение восстановлено."
    ],
    ErrSwapCritical => [
        "Problème pendant la mise en place. Aucune donnée n'est perdue : l'ancienne save est dans « {0} ».",
        "Problem while putting the save in place. No data is lost: the old save is in \"{0}\".",
        "Problema al colocar la partida. No se perdió ningún dato: la anterior está en «{0}».",
        "Problem beim Einsetzen. Es ging nichts verloren: Der alte Spielstand liegt in „{0}“.",
        "Problema durante la sostituzione. Nessun dato perso: il vecchio salvataggio è in «{0}».",
        "Problema ao colocar o save. Nenhum dado foi perdido: o save antigo está em \"{0}\".",
        "Проблема при установке. Данные не потеряны: старое сохранение находится в «{0}»."
    ],
    ErrLiveMissing => [
        "Le dossier des saves n'existe pas : {0}", "The save folder does not exist: {0}",
        "La carpeta de partidas no existe: {0}", "Der Spielstand-Ordner existiert nicht: {0}",
        "La cartella dei salvataggi non esiste: {0}", "A pasta de saves não existe: {0}",
        "Папка сохранений не существует: {0}"
    ],
    ErrLiveEmpty => [
        "L'emplacement actif est vide : rien à archiver.", "The active location is empty: nothing to archive.",
        "La ubicación activa está vacía: nada que archivar.", "Der aktive Speicherort ist leer: nichts zu archivieren.",
        "La posizione attiva è vuota: nulla da archiviare.", "O local ativo está vazio: nada a arquivar.",
        "Активная папка пуста: архивировать нечего."
    ],
    ErrNoParent => [
        "Ce dossier n'a pas de dossier parent où créer SaveManager : {0}",
        "This folder has no parent folder in which to create SaveManager: {0}",
        "Esta carpeta no tiene carpeta superior donde crear SaveManager: {0}",
        "Dieser Ordner hat keinen übergeordneten Ordner für SaveManager: {0}",
        "Questa cartella non ha una cartella superiore in cui creare SaveManager: {0}",
        "Esta pasta não tem pasta superior para criar o SaveManager: {0}",
        "У этой папки нет родительской папки для SaveManager: {0}"
    ],
    ErrNeedPath => [
        "Choisis d'abord l'emplacement des saves du jeu.", "Choose the game save location first.",
        "Elige primero la ubicación de las partidas del juego.", "Wähle zuerst den Speicherort der Spielstände.",
        "Scegli prima la posizione dei salvataggi del gioco.", "Escolha primeiro o local dos saves do jogo.",
        "Сначала выберите папку сохранений игры."
    ],
    SecLanguage => [
        "LANGUE",
        "LANGUAGE",
        "IDIOMA",
        "SPRACHE",
        "LINGUA",
        "IDIOMA",
        "ЯЗЫК"
    ],
    LangHint => [
        "Auto suit la langue de Windows (actuellement : {0}).",
        "Auto follows the Windows language (currently: {0}).",
        "Auto sigue el idioma de Windows (actualmente: {0}).",
        "Auto folgt der Windows-Sprache (aktuell: {0}).",
        "Auto segue la lingua di Windows (attualmente: {0}).",
        "Auto segue o idioma do Windows (atualmente: {0}).",
        "Авто — язык Windows (сейчас: {0})."
    ],
    SecGame => [
        "SAUVEGARDES DU JEU",
        "GAME SAVES",
        "PARTIDAS DEL JUEGO",
        "SPIELSTÄNDE DES SPIELS",
        "SALVATAGGI DEL GIOCO",
        "SAVES DO JOGO",
        "СОХРАНЕНИЯ ИГРЫ"
    ],
    SecDisplay => [
        "AFFICHAGE",
        "DISPLAY",
        "PANTALLA",
        "ANZEIGE",
        "SCHERMO",
        "EXIBIÇÃO",
        "ЭКРАН"
    ],
    ScaleHint => [
        "Taille de l'interface. Auto suit l'échelle de Windows. Raccourcis : Ctrl + / Ctrl - / Ctrl 0.",
        "Interface size. Auto follows the Windows scaling. Shortcuts: Ctrl + / Ctrl - / Ctrl 0.",
        "Tamaño de la interfaz. Auto sigue la escala de Windows. Atajos: Ctrl + / Ctrl - / Ctrl 0.",
        "Größe der Oberfläche. Auto folgt der Windows-Skalierung. Tastenkürzel: Strg + / Strg - / Strg 0.",
        "Dimensione dell'interfaccia. Auto segue la scala di Windows. Scorciatoie: Ctrl + / Ctrl - / Ctrl 0.",
        "Tamanho da interface. Auto segue a escala do Windows. Atalhos: Ctrl + / Ctrl - / Ctrl 0.",
        "Размер интерфейса. Авто — масштаб Windows. Горячие клавиши: Ctrl + / Ctrl - / Ctrl 0."
    ],
    FolderSavesDesc => [
        "Tes saves en .zip, une par nom (Jason, 100%…). Toujours la dernière version.",
        "Your saves as .zip files, one per name (Jason, 100%…). Always the latest version.",
        "Tus partidas en .zip, una por nombre (Jason, 100%…). Siempre la última versión.",
        "Deine Spielstände als .zip, einer pro Name (Jason, 100%…). Immer die neueste Version.",
        "I tuoi salvataggi in .zip, uno per nome (Jason, 100%…). Sempre l'ultima versione.",
        "Seus saves em .zip, um por nome (Jason, 100%…). Sempre a versão mais recente.",
        "Ваши сохранения в .zip, по одному на имя (Jason, 100%…). Всегда последняя версия."
    ],
    FolderCurrentDesc => [
        "Les anciennes versions et les saves remplacées. Rien n'y est jamais supprimé.",
        "Old versions and replaced saves. Nothing in here is ever deleted.",
        "Versiones anteriores y partidas reemplazadas. Aquí nunca se elimina nada.",
        "Ältere Versionen und ersetzte Spielstände. Hier wird nie etwas gelöscht.",
        "Versioni precedenti e salvataggi sostituiti. Qui non viene mai eliminato nulla.",
        "Versões antigas e saves substituídos. Nada aqui é apagado.",
        "Старые версии и заменённые сохранения. Здесь ничего не удаляется."
    ],
    OriginSaves => [
        "MES SAVES",
        "MY SAVES",
        "MIS PARTIDAS",
        "MEINE STÄNDE",
        "MIEI SALVATAGGI",
        "MEUS SAVES",
        "МОИ СОХР."
    ],
    OriginCurrent => [
        "ANCIENNE VERSION",
        "OLD VERSION",
        "VERSIÓN ANTERIOR",
        "ÄLTERE VERSION",
        "VERSIONE PRECEDENTE",
        "VERSÃO ANTIGA",
        "СТАРАЯ ВЕРСИЯ"
    ],
    BtnRename => [
        "Renommer",
        "Rename",
        "Renombrar",
        "Umbenennen",
        "Rinomina",
        "Renomear",
        "Переименовать"
    ],
    BtnApply => [
        "Valider",
        "Confirm",
        "Confirmar",
        "Bestätigen",
        "Conferma",
        "Confirmar",
        "ОК"
    ],
    ErrRenameInvalid => [
        "Nom invalide : il ne doit pas être vide ni contenir \\ / : * ? \" < > |",
        "Invalid name: it must not be empty or contain \\ / : * ? \" < > |",
        "Nombre no válido: no puede estar vacío ni contener \\ / : * ? \" < > |",
        "Ungültiger Name: er darf nicht leer sein und keines der Zeichen \\ / : * ? \" < > | enthalten",
        "Nome non valido: non può essere vuoto né contenere \\ / : * ? \" < > |",
        "Nome inválido: não pode estar vazio nem conter \\ / : * ? \" < > |",
        "Недопустимое имя: оно не должно быть пустым или содержать \\ / : * ? \" < > |"
    ],
    ErrRenameExists => [
        "« {0} » existe déjà. Choisis un autre nom.",
        "\"{0}\" already exists. Choose another name.",
        "«{0}» ya existe. Elige otro nombre.",
        "„{0}“ existiert bereits. Wähle einen anderen Namen.",
        "«{0}» esiste già. Scegli un altro nome.",
        "\"{0}\" já existe. Escolha outro nome.",
        "«{0}» уже существует. Выберите другое имя."
    ],
    OkRenamed => [
        "Renommée en « {0} ».",
        "Renamed to \"{0}\".",
        "Renombrada a «{0}».",
        "Umbenannt in „{0}“.",
        "Rinominata in «{0}».",
        "Renomeada para \"{0}\".",
        "Переименовано в «{0}»."
    ],
    BtnOpenFolder => [
        "Ouvrir le dossier",
        "Open folder",
        "Abrir carpeta",
        "Ordner öffnen",
        "Apri cartella",
        "Abrir pasta",
        "Открыть папку"
    ],
    ErrIo => [
        "Erreur : {0}", "Error: {0}", "Error: {0}", "Fehler: {0}", "Errore: {0}", "Erro: {0}", "Ошибка: {0}"
    ],
    LiveSavedInfo => [
        "Rien à archiver : cette save est déjà dans tes archives.",
        "Nothing to archive: this save is already in your archive.",
        "Nada que archivar: esta partida ya está en tus archivos.",
        "Nichts zu archivieren: Dieser Spielstand ist bereits im Archiv.",
        "Niente da archiviare: questo salvataggio è già nel tuo archivio.",
        "Nada a arquivar: este save já está no seu arquivo.",
        "Архивировать нечего: это сохранение уже в архиве."
    ],
    LiveOldInfo => [
        "Ancienne version de « {0} » : elle est gardée dans Current.",
        "Old version of \"{0}\": it is kept in Current.",
        "Versión anterior de «{0}»: se conserva en Current.",
        "Ältere Version von „{0}“: Sie liegt in Current.",
        "Versione precedente di «{0}»: è conservata in Current.",
        "Versão antiga de \"{0}\": está guardada em Current.",
        "Старая версия «{0}»: она хранится в Current."
    ],
    LiveModifiedInfo => [
        "Basée sur « {0} » et modifiée depuis. Elle sera archivée au prochain changement.",
        "Based on \"{0}\" and changed since. It will be archived at the next switch.",
        "Basada en «{0}» y modificada desde entonces. Se archivará en el próximo cambio.",
        "Basiert auf „{0}“ und wurde seitdem verändert. Sie wird beim nächsten Wechsel archiviert.",
        "Basato su «{0}» e modificato da allora. Verrà archiviato al prossimo cambio.",
        "Baseado em \"{0}\" e alterado desde então. Será arquivado na próxima troca.",
        "Основано на «{0}» и изменено с тех пор. Будет архивировано при следующей смене."
    ],
    LiveUnknownInfo => [
        "Cette save ne correspond à aucune de tes saves. Archive-la pour la garder (nom proposé : « {0} »).",
        "This save doesn't match any of your saves. Archive it to keep it (suggested name: \"{0}\").",
        "Esta partida no coincide con ninguna de las tuyas. Archívala para conservarla (nombre propuesto: «{0}»).",
        "Dieser Spielstand passt zu keinem deiner Spielstände. Archiviere ihn, um ihn zu behalten (Vorschlag: „{0}“).",
        "Questo salvataggio non corrisponde a nessuno dei tuoi. Archivialo per conservarlo (nome proposto: «{0}»).",
        "Este save não corresponde a nenhum dos seus. Arquive-o para guardá-lo (nome sugerido: \"{0}\").",
        "Это сохранение не совпадает ни с одним из ваших. Архивируйте его, чтобы сохранить (предлагаемое имя: «{0}»)."
    ],
    UnknownTitle => [
        "Save inconnue",
        "Unknown save",
        "Partida desconocida",
        "Unbekannter Spielstand",
        "Salvataggio sconosciuto",
        "Save desconhecido",
        "Неизвестное сохранение"
    ],
    LiveTooBig => [
        "Ce dossier contient énormément de fichiers : ce n'est sûrement pas un dossier de saves. Vérifie les options.",
        "This folder holds an enormous number of files: it is surely not a save folder. Check the settings.",
        "Esta carpeta contiene una enorme cantidad de archivos: seguro que no es una carpeta de partidas. Revisa las opciones.",
        "Dieser Ordner enthält enorm viele Dateien: Das ist sicher kein Spielstand-Ordner. Bitte Einstellungen prüfen.",
        "Questa cartella contiene moltissimi file: di sicuro non è una cartella di salvataggi. Controlla le impostazioni.",
        "Esta pasta contém uma quantidade enorme de arquivos: certamente não é uma pasta de saves. Verifique as opções.",
        "В этой папке огромное число файлов: это точно не папка сохранений. Проверьте настройки."
    ],
    LiveUnreadable => [
        "Fichiers illisibles pour l'instant : le jeu est peut-être ouvert.",
        "Files unreadable for now: the game may be running.",
        "Archivos ilegibles por ahora: puede que el juego esté abierto.",
        "Dateien derzeit nicht lesbar: Vielleicht läuft das Spiel.",
        "File illeggibili per ora: il gioco potrebbe essere aperto.",
        "Arquivos ilegíveis no momento: o jogo pode estar aberto.",
        "Файлы пока недоступны: возможно, игра запущена."
    ],
    BadgeActive => [
        "ACTIVE",
        "ACTIVE",
        "ACTIVA",
        "AKTIV",
        "ATTIVO",
        "ATIVO",
        "АКТИВНО"
    ],
    BadgeModified => [
        "MODIFIÉE",
        "MODIFIED",
        "MODIFICADA",
        "GEÄNDERT",
        "MODIFICATO",
        "ALTERADO",
        "ИЗМЕНЕНО"
    ],
    BadgeUnknown => [
        "INCONNUE",
        "UNKNOWN",
        "DESCONOCIDA",
        "UNBEKANNT",
        "SCONOSCIUTO",
        "DESCONHECIDO",
        "НЕИЗВЕСТНО"
    ],
    SectionHistory => [
        "Anciennes versions",
        "Old versions",
        "Versiones anteriores",
        "Ältere Versionen",
        "Versioni precedenti",
        "Versões antigas",
        "Старые версии"
    ],
    HistoryHint => [
        "Rien n'est écrasé : quand une save est mise à jour, sa version précédente est rangée ici. Tu peux la recharger.",
        "Nothing is overwritten: when a save is updated, its previous version is kept here. You can load it again.",
        "No se sobrescribe nada: cuando una partida se actualiza, su versión anterior se guarda aquí. Puedes volver a cargarla.",
        "Nichts wird überschrieben: Wird ein Spielstand aktualisiert, landet die vorherige Version hier. Du kannst sie erneut laden.",
        "Nulla viene sovrascritto: quando un salvataggio viene aggiornato, la versione precedente resta qui. Puoi ricaricarla.",
        "Nada é sobrescrito: quando um save é atualizado, a versão anterior fica aqui. Você pode carregá-la de novo.",
        "Ничего не перезаписывается: при обновлении сохранения его прежняя версия остаётся здесь. Её можно загрузить снова."
    ],
    BusyWith => [
        "Une action est déjà en cours : {0}. Patiente un instant, rien n'est perdu.",
        "An action is already running: {0}. Please wait a moment, nothing is lost.",
        "Ya hay una acción en curso: {0}. Espera un momento, no se pierde nada.",
        "Es läuft bereits eine Aktion: {0}. Bitte einen Moment warten, nichts geht verloren.",
        "C'è già un'azione in corso: {0}. Attendi un attimo, non si perde nulla.",
        "Já há uma ação em andamento: {0}. Aguarde um instante, nada é perdido.",
        "Уже выполняется действие: {0}. Подождите немного, ничего не теряется."
    ],
    ActLoad => [
        "Chargement de « {0} »",
        "Loading \"{0}\"",
        "Cargando «{0}»",
        "„{0}“ wird geladen",
        "Caricamento di «{0}»",
        "Carregando \"{0}\"",
        "Загрузка «{0}»"
    ],
    ActArchive => [
        "Archivage de la save active",
        "Archiving the active save",
        "Archivando la partida activa",
        "Aktiver Spielstand wird archiviert",
        "Archiviazione del salvataggio attivo",
        "Arquivando o save ativo",
        "Архивация активного сохранения"
    ],
    ActImport => [
        "Ajout de « {0} »",
        "Adding \"{0}\"",
        "Añadiendo «{0}»",
        "„{0}“ wird hinzugefügt",
        "Aggiunta di «{0}»",
        "Adicionando \"{0}\"",
        "Добавление «{0}»"
    ],
    ActRename => [
        "Renommage de « {0} »",
        "Renaming \"{0}\"",
        "Renombrando «{0}»",
        "„{0}“ wird umbenannt",
        "Rinomina di «{0}»",
        "Renomeando \"{0}\"",
        "Переименование «{0}»"
    ],
    ActScan => [
        "Analyse des saves",
        "Scanning saves",
        "Analizando partidas",
        "Spielstände werden analysiert",
        "Analisi dei salvataggi",
        "Analisando saves",
        "Анализ сохранений"
    ],
    StepScan => [
        "Analyse des saves…",
        "Scanning the saves…",
        "Analizando las partidas…",
        "Spielstände werden analysiert…",
        "Analisi dei salvataggi…",
        "Analisando os saves…",
        "Анализ сохранений…"
    ],
    StepIdentify => [
        "Identification de la save active…",
        "Identifying the active save…",
        "Identificando la partida activa…",
        "Aktiver Spielstand wird erkannt…",
        "Riconoscimento del salvataggio attivo…",
        "Identificando o save ativo…",
        "Определение активного сохранения…"
    ],
    StepCopy => [
        "Copie de l'archive…",
        "Copying the archive…",
        "Copiando el archivo…",
        "Archiv wird kopiert…",
        "Copia dell'archivio…",
        "Copiando o arquivo…",
        "Копирование архива…"
    ],
    StepFinish => [
        "Vérification finale…",
        "Final check…",
        "Comprobación final…",
        "Abschlussprüfung…",
        "Verifica finale…",
        "Verificação final…",
        "Финальная проверка…"
    ],
    StepRename => [
        "Renommage…",
        "Renaming…",
        "Renombrando…",
        "Wird umbenannt…",
        "Rinomina…",
        "Renomeando…",
        "Переименование…"
    ],
    OkLoadedStored => [
        "« {0} » chargée. L'ancienne save était déjà archivée (« {1} »).",
        "\"{0}\" loaded. The previous save was already archived (\"{1}\").",
        "«{0}» cargada. La partida anterior ya estaba archivada («{1}»).",
        "„{0}“ geladen. Der vorherige Spielstand war bereits archiviert („{1}“).",
        "«{0}» caricato. Il salvataggio precedente era già archiviato («{1}»).",
        "\"{0}\" carregado. O save anterior já estava arquivado (\"{1}\").",
        "«{0}» загружено. Прежнее сохранение уже было в архиве («{1}»)."
    ],
    OkLoadedUpdated => [
        "« {0} » chargée. « {1} » a été mise à jour avec ta progression ; son ancienne version est dans Current.",
        "\"{0}\" loaded. \"{1}\" was updated with your progress; its previous version is in Current.",
        "«{0}» cargada. «{1}» se actualizó con tu progreso; su versión anterior está en Current.",
        "„{0}“ geladen. „{1}“ wurde mit deinem Fortschritt aktualisiert; die vorherige Version liegt in Current.",
        "«{0}» caricato. «{1}» è stato aggiornato con i tuoi progressi; la versione precedente è in Current.",
        "\"{0}\" carregado. \"{1}\" foi atualizado com seu progresso; a versão anterior está em Current.",
        "«{0}» загружено. «{1}» обновлено с вашим прогрессом; прежняя версия лежит в Current."
    ],
    OkLoadedNew => [
        "« {0} » chargée. L'ancienne save, inconnue, est archivée sous « {1} » : renomme-la si tu veux.",
        "\"{0}\" loaded. The old, unknown save is archived as \"{1}\": rename it if you like.",
        "«{0}» cargada. La partida anterior, desconocida, se archivó como «{1}»: renómbrala si quieres.",
        "„{0}“ geladen. Der alte, unbekannte Spielstand ist als „{1}“ archiviert: Benenne ihn bei Bedarf um.",
        "«{0}» caricato. Il vecchio salvataggio, sconosciuto, è archiviato come «{1}»: rinominalo se vuoi.",
        "\"{0}\" carregado. O save antigo, desconhecido, foi arquivado como \"{1}\": renomeie-o se quiser.",
        "«{0}» загружено. Прежнее, неизвестное сохранение архивировано как «{1}»: при желании переименуйте его."
    ],
    OkLoadedKept => [
        "« {0} » rechargée. Ta progression est gardée dans Current (« {1} »).",
        "\"{0}\" reloaded. Your progress is kept in Current (\"{1}\").",
        "«{0}» recargada. Tu progreso se conserva en Current («{1}»).",
        "„{0}“ neu geladen. Dein Fortschritt liegt in Current („{1}“).",
        "«{0}» ricaricato. I tuoi progressi sono in Current («{1}»).",
        "\"{0}\" recarregado. Seu progresso está guardado em Current (\"{1}\").",
        "«{0}» загружено заново. Ваш прогресс сохранён в Current («{1}»)."
    ],
    OkAlreadyActive => [
        "« {0} » est déjà la save active : rien n'a changé.",
        "\"{0}\" is already the active save: nothing changed.",
        "«{0}» ya es la partida activa: no ha cambiado nada.",
        "„{0}“ ist bereits der aktive Spielstand: Es hat sich nichts geändert.",
        "«{0}» è già il salvataggio attivo: nulla è cambiato.",
        "\"{0}\" já é o save ativo: nada mudou.",
        "«{0}» уже активно: ничего не изменилось."
    ],
    OkAlreadySaved => [
        "Rien à faire : la save active est déjà archivée sous « {0} ».",
        "Nothing to do: the active save is already archived as \"{0}\".",
        "Nada que hacer: la partida activa ya está archivada como «{0}».",
        "Nichts zu tun: Der aktive Spielstand ist bereits als „{0}“ archiviert.",
        "Niente da fare: il salvataggio attivo è già archiviato come «{0}».",
        "Nada a fazer: o save ativo já está arquivado como \"{0}\".",
        "Делать нечего: активное сохранение уже архивировано как «{0}»."
    ],
    OkArchivedReplaced => [
        "« {0} » mise à jour. L'ancienne version est gardée dans Current.",
        "\"{0}\" updated. The previous version is kept in Current.",
        "«{0}» actualizada. La versión anterior se conserva en Current.",
        "„{0}“ aktualisiert. Die vorherige Version liegt in Current.",
        "«{0}» aggiornato. La versione precedente è in Current.",
        "\"{0}\" atualizado. A versão anterior está guardada em Current.",
        "«{0}» обновлено. Прежняя версия хранится в Current."
    ],
    OkArchivedNew => [
        "Save inconnue archivée sous « {0} ». Tu peux la renommer.",
        "Unknown save archived as \"{0}\". You can rename it.",
        "Partida desconocida archivada como «{0}». Puedes renombrarla.",
        "Unbekannter Spielstand als „{0}“ archiviert. Du kannst ihn umbenennen.",
        "Salvataggio sconosciuto archiviato come «{0}». Puoi rinominarlo.",
        "Save desconhecido arquivado como \"{0}\". Você pode renomeá-lo.",
        "Неизвестное сохранение архивировано как «{0}». Его можно переименовать."
    ],
    ErrBusyInstance => [
        "Une autre fenêtre de SaveManager travaille sur ces saves. Attends qu'elle ait terminé. Rien n'a été modifié.",
        "Another SaveManager window is working on these saves. Wait until it has finished. Nothing was changed.",
        "Otra ventana de SaveManager está trabajando con estas partidas. Espera a que termine. No se modificó nada.",
        "Ein anderes SaveManager-Fenster arbeitet an diesen Spielständen. Warte, bis es fertig ist. Es wurde nichts geändert.",
        "Un'altra finestra di SaveManager sta lavorando su questi salvataggi. Attendi che finisca. Non è stato modificato nulla.",
        "Outra janela do SaveManager está trabalhando nestes saves. Aguarde terminar. Nada foi alterado.",
        "Другое окно SaveManager работает с этими сохранениями. Дождитесь его завершения. Ничего не изменено."
    ],
    ErrTooBig => [
        "Ce dossier contient beaucoup trop de fichiers pour être un dossier de saves. Choisis le dossier que le jeu lit vraiment (ex. …\\7952987A\\saves). Rien n'a été modifié.",
        "This folder holds far too many files to be a save folder. Pick the folder the game really reads (e.g. …\\7952987A\\saves). Nothing was changed.",
        "Esta carpeta contiene demasiados archivos para ser una carpeta de partidas. Elige la carpeta que el juego lee de verdad (p. ej. …\\7952987A\\saves). No se modificó nada.",
        "Dieser Ordner enthält viel zu viele Dateien für einen Spielstand-Ordner. Wähle den Ordner, den das Spiel wirklich liest (z. B. …\\7952987A\\saves). Es wurde nichts geändert.",
        "Questa cartella contiene troppi file per essere una cartella di salvataggi. Scegli la cartella che il gioco legge davvero (es. …\\7952987A\\saves). Non è stato modificato nulla.",
        "Esta pasta tem arquivos demais para ser uma pasta de saves. Escolha a pasta que o jogo realmente lê (ex.: …\\7952987A\\saves). Nada foi alterado.",
        "В этой папке слишком много файлов для папки сохранений. Выберите папку, которую игра действительно читает (напр. …\\7952987A\\saves). Ничего не изменено."
    ],
    ErrNotInLibrary => [
        "Cette archive n'est plus dans Saves ni dans Current (déplacée ?). Actualise la liste. Rien n'a été modifié.",
        "This archive is no longer in Saves or Current (moved?). Refresh the list. Nothing was changed.",
        "Este archivo ya no está en Saves ni en Current (¿movido?). Actualiza la lista. No se modificó nada.",
        "Dieses Archiv liegt nicht mehr in Saves oder Current (verschoben?). Aktualisiere die Liste. Es wurde nichts geändert.",
        "Questo archivio non è più in Saves né in Current (spostato?). Aggiorna l'elenco. Non è stato modificato nulla.",
        "Este arquivo não está mais em Saves nem em Current (movido?). Atualize a lista. Nada foi alterado.",
        "Этого архива больше нет в Saves или Current (перемещён?). Обновите список. Ничего не изменено."
    ],
    ClosePending => [
        "Une opération est en cours : la fenêtre se fermera dès qu'elle sera terminée, sans rien interrompre.",
        "An operation is running: the window will close as soon as it has finished, without interrupting anything.",
        "Hay una operación en curso: la ventana se cerrará en cuanto termine, sin interrumpir nada.",
        "Ein Vorgang läuft: Das Fenster schließt sich, sobald er beendet ist – nichts wird unterbrochen.",
        "Un'operazione è in corso: la finestra si chiuderà appena terminata, senza interrompere nulla.",
        "Uma operação está em andamento: a janela fechará assim que ela terminar, sem interromper nada.",
        "Идёт операция: окно закроется сразу после её завершения, ничего не прерывая."
    ],
    LeftoverWarn => [
        "Une opération précédente a été interrompue. Rien n'est perdu : les fichiers restants sont dans « {0} ».",
        "A previous operation was interrupted. Nothing is lost: the remaining files are in \"{0}\".",
        "Una operación anterior se interrumpió. No se perdió nada: los archivos restantes están en «{0}».",
        "Ein früherer Vorgang wurde unterbrochen. Nichts ging verloren: Die übrigen Dateien liegen in „{0}“.",
        "Un'operazione precedente è stata interrotta. Non si è perso nulla: i file rimasti sono in «{0}».",
        "Uma operação anterior foi interrompida. Nada foi perdido: os arquivos restantes estão em \"{0}\".",
        "Предыдущая операция была прервана. Ничего не потеряно: оставшиеся файлы лежат в «{0}»."
    ],
    ConfirmSaved => [
        "La save actuelle est déjà archivée : rien de plus à faire.",
        "The current save is already archived: nothing more to do.",
        "La partida actual ya está archivada: no hay nada más que hacer.",
        "Der aktuelle Spielstand ist bereits archiviert: Nichts weiter zu tun.",
        "Il salvataggio attuale è già archiviato: nulla da fare.",
        "O save atual já está arquivado: nada mais a fazer.",
        "Текущее сохранение уже в архиве: больше ничего делать не нужно."
    ],
    ConfirmModified => [
        "Ta progression sur « {0} » sera archivée dans « {0} ». L'ancienne version de « {0} » ira dans Current.",
        "Your progress on \"{0}\" will be archived into \"{0}\". The previous version of \"{0}\" goes to Current.",
        "Tu progreso en «{0}» se archivará en «{0}». La versión anterior de «{0}» irá a Current.",
        "Dein Fortschritt bei „{0}“ wird in „{0}“ archiviert. Die vorherige Version von „{0}“ kommt nach Current.",
        "I tuoi progressi su «{0}» saranno archiviati in «{0}». La versione precedente di «{0}» andrà in Current.",
        "Seu progresso em \"{0}\" será arquivado em \"{0}\". A versão anterior de \"{0}\" vai para Current.",
        "Ваш прогресс в «{0}» будет архивирован в «{0}». Прежняя версия «{0}» уйдёт в Current."
    ],
    ConfirmUnknown => [
        "La save actuelle est inconnue : elle sera archivée sous « {0} » (tu pourras la renommer).",
        "The current save is unknown: it will be archived as \"{0}\" (you can rename it).",
        "La partida actual es desconocida: se archivará como «{0}» (podrás renombrarla).",
        "Der aktuelle Spielstand ist unbekannt: Er wird als „{0}“ archiviert (du kannst ihn umbenennen).",
        "Il salvataggio attuale è sconosciuto: sarà archiviato come «{0}» (potrai rinominarlo).",
        "O save atual é desconhecido: será arquivado como \"{0}\" (você poderá renomeá-lo).",
        "Текущее сохранение неизвестно: оно будет архивировано как «{0}» (его можно переименовать)."
    ],
    ConfirmRevert => [
        "Tu recharges la save sur laquelle tu jouais : ta progression sera gardée dans Current.",
        "You are reloading the save you were playing: your progress will be kept in Current.",
        "Vas a recargar la partida en la que jugabas: tu progreso se conservará en Current.",
        "Du lädst den Spielstand neu, auf dem du gespielt hast: Dein Fortschritt bleibt in Current erhalten.",
        "Stai ricaricando il salvataggio su cui giocavi: i tuoi progressi resteranno in Current.",
        "Você está recarregando o save em que jogava: seu progresso será guardado em Current.",
        "Вы заново загружаете сохранение, в котором играли: ваш прогресс сохранится в Current."
    ],
    ConfirmOld => [
        "La save actuelle est une ancienne version déjà gardée : rien de plus à faire.",
        "The current save is an old version that is already kept: nothing more to do.",
        "La partida actual es una versión anterior ya guardada: no hay nada más que hacer.",
        "Der aktuelle Spielstand ist eine bereits gesicherte ältere Version: Nichts weiter zu tun.",
        "Il salvataggio attuale è una versione precedente già conservata: nulla da fare.",
        "O save atual é uma versão antiga já guardada: nada mais a fazer.",
        "Текущее сохранение — старая версия, которая уже хранится: больше ничего делать не нужно."
    ],
}

pub fn tr(lang: Lang, key: Key) -> &'static str {
    table(key)[lang as usize]
}

/// Traduit puis remplace {0}, {1}… par les arguments.
pub fn fmt(lang: Lang, key: Key, args: &[&str]) -> String {
    let mut s = tr(lang, key).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), a);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(s: &str) -> Vec<usize> {
        (0..4).filter(|i| s.contains(&format!("{{{i}}}"))).collect()
    }

    #[test]
    fn every_language_is_filled_and_uses_the_same_placeholders() {
        for &key in ALL_KEYS {
            let reference = placeholders(tr(Lang::Fr, key));
            for lang in ALL_LANGS {
                let text = tr(lang, key);
                assert!(!text.trim().is_empty(), "{key:?} vide en {}", lang.code());
                assert_eq!(
                    placeholders(text),
                    reference,
                    "{key:?} : placeholders différents en {}",
                    lang.code()
                );
            }
        }
    }

    #[test]
    fn language_codes_resolve() {
        assert_eq!(Lang::from_code("fr-FR"), Some(Lang::Fr));
        assert_eq!(Lang::from_code("pt_BR"), Some(Lang::Pt));
        assert_eq!(Lang::from_code("RU"), Some(Lang::Ru));
        assert_eq!(Lang::from_code("ja-JP"), None);
        assert_eq!(Lang::resolve("de"), Lang::De);
    }

    #[test]
    fn fmt_replaces_arguments() {
        let s = fmt(Lang::En, Key::OkLoadedArchived, &["a.zip", "b.zip"]);
        assert!(s.contains("a.zip") && s.contains("b.zip") && !s.contains('{'));
    }
}
