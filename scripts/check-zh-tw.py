from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
STRING = r'"(?:[^"\\]|\\.)*"'
CALL = re.compile(r'\btf?!\s*\(\s*(' + STRING + r')\s*,\s*(' + STRING +
                  r')((?:\s*,\s*\w+\s*:\s*' + STRING + r')*)')
ARM = re.compile(r'(\w+)\s*:\s*(' + STRING + r')')


def placeholders(value):
    # A Rust escape such as \u{2026} is punctuation, not a format argument.
    return sorted(re.findall(r'(?<!\\u){[^{}]*}', value))


def _load_locale_map(subdir: str) -> dict[str, str]:
    """Return {en_text: zh_tw_text} for locales/<subdir>/{en,zh-tw}.toml."""
    base = ROOT / 'locales' / subdir if subdir else ROOT / 'locales'
    en = tomllib.loads((base / 'en.toml').read_text(encoding='utf-8-sig'))
    tw = tomllib.loads((base / 'zh-tw.toml').read_text(encoding='utf-8-sig'))
    return {en_val: tw[k] for k, en_val in en.items() if k in tw}


def _load_all_zh_tw_by_key() -> tuple[dict[str, str], dict[str, str]]:
    en, tw = {}, {}
    for path in sorted((ROOT / 'locales').rglob('en.toml')):
        en.update(tomllib.loads(path.read_text(encoding='utf-8-sig')))
    for path in sorted((ROOT / 'locales').rglob('zh-tw.toml')):
        tw.update(tomllib.loads(path.read_text(encoding='utf-8-sig')))
    return en, tw


def check():
    tables_map = _load_locale_map('tables')
    keys = {f'"{k}"' for k in tables_map}

    launcher = (ROOT / 'src/main.rs').read_text(encoding='utf-8')
    bar_hints = re.findall(STRING, next(line for line in launcher.splitlines() if 'Desktop hotkeys' in line))
    bar_en = bar_hints[1][1:-1]
    bar_tw_rows = [(k, v) for k, v in tables_map.items() if 'Desktop hotkeys' in k]
    if (not bar_tw_rows or any('Win+Ctrl+1/2/3' not in value for value in bar_hints) or
            any(k != bar_en or 'Win+Ctrl+1/2/3' not in v for k, v in bar_tw_rows)):
        yield 'The virtual desktop shortcut descriptions do not match the default Win+Ctrl+number.'

    common_map = _load_locale_map('common')
    purge_tw = common_map.get('Remove Windows junk (irreversible)', '')
    if not all(term in purge_tw for term in ('應用程式', '無法復原')):
        yield 'The purge command must warn about irreversible app removal.'

    for key in ('Text file', 'Media file'):
        if f'"{key}"' not in keys:
            yield f'Missing file association label: {key}'

    rtaskmgr_map = _load_locale_map('rtaskmgr-win32')
    disk_tw = next((v for k, v in rtaskmgr_map.items() if 'The disk responds slowly' in k), '')
    if '{:.0} ms' not in disk_tw.split('%')[0]:
        yield 'Disk response time must precede the busy percentage.'

    en_all, tw_all = _load_all_zh_tw_by_key()
    actions = (ROOT / 'common/src/shortcuts/catalog.rs').read_text(encoding='utf-8').split('actions! {', 1)[1].split('\n}', 1)[0]
    for row in actions.splitlines():
        fields = re.findall(STRING, row)
        if fields:
            label_key = fields[-1][1:-1]
            if not tw_all.get(label_key):
                yield f'Missing shortcut zh-TW translation for {fields[0]} ({label_key})'

    # (start marker, end marker, index of English string per row)
    groups = {
        'plugins/topbar/src/emoji.rs': ('const CATS:', '\n];', 1),
        'src/voice_plugin.rs': ('const VOICE_PLUGIN:', '\n    };', 1),
        'src/main.rs': ('const PLUGINS:', '\n];', 1),
        'common/src/style/glass.rs': ('pub const START_LINKS:', '\n];', 2),
        'plugins/rust-search/src/run.rs': ('pub const KNOWN:', '\n];', 2),
        'plugins/oxid-settings/src/accent.rs': ('const ACCENTS:', '\n];', 1),
        'plugins/wintools/src/gui/mod.rs': ('const TOOLS:', '\n];', 2),
        'src/install/wintools_links.rs': ('pub(crate) const WT_LINKS:', '\n];', 1),
    }
    voice = (ROOT / 'src/voice_plugin.rs').read_text(encoding='utf-8')
    voice_strings = re.findall(r'\bTr\(\s*' + STRING + r'\s*,\s*(' + STRING + r')', voice)
    if len(voice_strings) != 3:
        yield 'Voice plugin must have title, description and warning translations.'
    for key in voice_strings:
        if key not in keys:
            yield f'Voice plugin: missing table entry for {key}'

    for name, (start, end, index) in groups.items():
        source = (ROOT / name).read_text(encoding='utf-8')
        rows = source.split(start, 1)[1].split(end, 1)[0].splitlines()
        for row in rows:
            fields = re.findall(STRING, row)
            if len(fields) > index and fields[index] not in keys and fields[index] not in ('"Microsoft Store"', '"Windows PowerShell"'):
                yield f'{name}: missing table entry for {fields[index]}'

    bar = ROOT / 'plugins/topbar/src'
    menu = (bar / 'main.rs').read_text(encoding='utf-8')
    for block in ('WINX_TOOLS', 'WINX_POWER'):
        for row in menu.split('const ' + block + ':')[1].split('\n];')[0].splitlines():
            fields = re.findall(STRING, row)
            if len(fields) > 1 and fields[1] not in keys:
                yield f'{block}: missing {fields[1]}'

    topbar_map = _load_locale_map('topbar')
    for label in (
        'Search emoji', 'No results', 'Search symbols',
        'Hidden icons', 'Volume', 'Start', 'Battery {p}%{}',
        'Added to Start: {}', 'Already in Start',
    ):
        if label not in topbar_map:
            yield f'topbar: missing zh-TW translation for {label}'

    for folder in ('src', 'common/src', 'plugins', 'ReShell'):
        for path in (ROOT / folder).rglob('*.rs'):
            if 'target' in path.relative_to(ROOT).parts:
                continue
            name = path.relative_to(ROOT).as_posix()
            source = path.read_text(encoding='utf-8')
            if name == 'common/src/lib.rs':
                source = source.split('#[cfg(test)]\nmod tests')[0]
            for match in CALL.finditer(source):
                if source[source.rfind('\n', 0, match.start()) + 1:match.start()].lstrip().startswith('//'):
                    continue
                en = match[2]
                tw = dict(ARM.findall(match[3])).get('tw')
                line = source.count('\n', 0, match.start()) + 1
                if not tw or tw == '""':
                    yield f'{name}:{line} missing tw: {en}'
                elif placeholders(en) != placeholders(tw):
                    yield f'{name}:{line} format mismatch: {en} / {tw}'
                elif en.split(r'\t')[1:] != tw.split(r'\t')[1:]:
                    yield f'{name}:{line} shortcut mismatch: {en} / {tw}'


if __name__ == '__main__':
    errors = list(check())
    for error in errors:
        print(error)
    print(f'{len(errors)} translation errors')
    sys.exit(bool(errors))
