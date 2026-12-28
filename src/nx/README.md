# Common code of the firmware

The part of NX Redux 2.5.1 (with the Russian edition's patch) that the apps built in this repository
share: the screen, buttons, power, settings and the client of the music service. GPL-3.0, see `LICENSE`.

Files are unchanged, except `music_client.c`: `#include <stdio.h>` was added, so that it compiles alone.
When the music service's protocol changes in the firmware (`music_service_protocol.h`), copy the files again.
