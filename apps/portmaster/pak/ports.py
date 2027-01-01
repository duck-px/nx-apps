# The engine of PortMaster (harbourmaster) for the screen in portmaster.elf. Run by PortMaster's own Python in its
# folder: one command per line on stdin (update, install NAME, remove NAME, cancel), answers on stdout, one per line,
# fields split by tabs:
#   progress <get|unpack> <done> <all>
#   list                    the catalogue is in the file named by argv[1]
#   end <0 done | 1 no runtime | 2 failed | 3 cancelled> <command> <name> <reason>
# The catalogue's pictures (95 MB in one archive) are not downloaded: the screen gets them one by one.
import json
import os
import queue
import sys
import threading
import time
from pathlib import Path

HERE = Path(os.environ.get('NX_PM_DIR') or os.getcwd())
sys.path.insert(0, str(HERE / 'exlibs'))
sys.path.insert(0, str(HERE / 'pylibs'))

OUT = os.fdopen(os.dup(1), 'w', encoding='utf-8')
os.dup2(2, 1)  # whatever the engine prints goes to the log

import harbourmaster  # noqa: E402
from harbourmaster.source import portmaster as source_api  # noqa: E402
from harbourmaster.util.callback import CancelEvent  # noqa: E402

RAW = {
    'pm': 'https://raw.githubusercontent.com/PortsMaster/PortMaster-New/main/ports/',
    'pmmv': 'https://raw.githubusercontent.com/PortsMaster-MV/PortMaster-MV-New/main/ports/',
}


def say(*words):
    OUT.write('\t'.join(str(w).replace('\t', ' ').replace('\n', ' ') for w in words) + '\n')
    OUT.flush()


class Screen(harbourmaster.Callback):
    def __init__(self):
        super().__init__()
        self.cancelled = False
        self.busy = False  # an install: only then there is something to show and to cancel
        self.last = 0

    def progress(self, message, amount, total=None, fmt=None):
        if self.cancelled and self.busy:
            raise CancelEvent('cancelled')
        if not self.busy or amount is None:
            return
        now = time.monotonic()
        if now - self.last > 0.2 or amount == total:
            self.last = now
            say('progress', 'get' if fmt == 'data' else 'unpack', amount, total or 0)

    def message_box(self, message, *_, **__):
        print(message, file=sys.stderr)
        return False


later = []  # sources whose pictures only come in an archive
whole = source_api.PortMasterV3._update_images


def no_images(self):
    if self._prefix not in RAW and self not in later:
        later.append(self)


source_api.PortMasterV3._update_images = no_images


def catalogue(hm, path):
    ports = []
    for name, p in hm.list_ports([]).items():
        a = p['attr']
        if a.get('exp'):
            continue
        prefix = next((k for k, s in hm.sources.items() if name in s.ports), '')
        source = hm.sources.get(prefix)
        local = (getattr(source, 'images', {}).get(name) or {}).get('screenshot')
        shot = (a.get('image') or {}).get('screenshot') or ''
        if not local and prefix in RAW and shot:
            # where the engine itself would put it
            local = f"{name[:-4]}.screenshot.{shot.rsplit('.', 1)[-1]}"
        have = hm.installed_ports.get(name) or hm.broken_ports.get(name)
        md5 = (p.get('source') or {}).get('md5')
        # items: what the port brings; its script is what the launcher starts
        items = p.get('items') or []
        script = next((i for i in items if i.lower().endswith('.sh')), '')
        ports.append({
            'name': name,
            'title': a.get('title') or name[:-4],
            'text': a.get('desc') or '',
            'need': a.get('inst') or '',
            'genres': a.get('genres') or [],
            'ready': bool(a.get('rtr')),
            'stores': [s['name'] for s in a.get('store') or [] if isinstance(s, dict) and s.get('name')],
            'size': hm.port_download_size(name) or 0,
            'state': 0 if have is None else 2 if md5 and (have.get('status') or {}).get('md5') not in (None, md5) else 1,
            'script': script,
            'folder': next((i.strip('/') for i in items if not i.lower().endswith('.sh')), ''),
            'shot': str(hm.cfg_dir / f'images_{prefix}' / local) if local else '',
            'url': f'{RAW[prefix]}{name[:-4]}/{shot}' if prefix in RAW and shot else '',
        })
    new = Path(str(path) + '.new')
    new.write_text(json.dumps(ports, ensure_ascii=False), encoding='utf-8')
    os.replace(new, path)
    say('list')


def main():
    path = Path(sys.argv[1])
    todo = queue.Queue()
    screen = Screen()

    def listen():
        for line in sys.stdin:
            line = line.strip()
            if line == 'cancel':
                screen.cancelled = True
            elif line:
                todo.put(line)
        todo.put('')

    threading.Thread(target=listen, daemon=True).start()
    with harbourmaster.make_temp_directory() as temp:
        hm = harbourmaster.HarbourMaster({'no-check': True, 'offline': True, 'quiet': True}, temp_dir=temp, callback=screen)
        hm.config['offline'] = False
        hm.cfg_data['first-run'] = False
        hm.save_config()
        while True:
            line = todo.get()
            if not line:
                return
            what, _, name = line.partition(' ')
            code, why = 0, ''
            screen.cancelled, screen.busy, screen.last = False, what == 'install', 0
            try:
                if what == 'update':
                    seen = [s._config.get('last_checked') for s in hm.sources.values()]
                    for s in list(hm.sources.values()):
                        s.update()
                    if seen == [s._config.get('last_checked') for s in hm.sources.values()]:
                        code = 2  # nothing answered
                elif what == 'install':
                    if hm.install_port(name) != 0:
                        code, why = 3 if screen.cancelled else 2, hm.last_install_error or ''
                    else:
                        for r in (hm.port_info(name) or {}).get('attr', {}).get('runtime') or []:
                            if not r.endswith('.squashfs'):
                                r += '.squashfs'
                            if not (hm.libs_dir / r).is_file():
                                code, why = 1, r
                elif what == 'remove':
                    code = 2 if hm.uninstall_port(name) != 0 else 0
            except CancelEvent:
                code = 3
            except Exception as e:  # the screen has to hear of it
                code, why = 2, str(e) or type(e).__name__
                harbourmaster.logger.exception('ports.py')
            screen.busy = False
            try:
                hm._PORT_INFO_CACHE.clear()
                hm._port_attrs_updated = True
                hm.load_ports()
                catalogue(hm, path)
            except Exception as e:
                harbourmaster.logger.exception('ports.py: catalogue')
                code, why = code or 2, why or str(e)
            say('end', code, what, name, why)
            while what == 'update' and later and todo.empty():
                s = later.pop()
                try:
                    whole(s)
                    s._load_images()
                    catalogue(hm, path)
                except Exception:
                    harbourmaster.logger.exception('ports.py: pictures')


if __name__ == '__main__':
    main()
