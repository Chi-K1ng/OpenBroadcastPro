# How the original works

Read from the unpacked main program (decompiled functions, embedded window designs, database statements and shipped settings). Nothing was run. Function addresses are in the main program unpacked from the installer. Values marked *estimated* were looked for and not found in the code.

The look is new (a futuristic skin, as asked); layout, names of controls and behaviour follow the evidence.

The build's own tests (`cargo test mech_check`) read this sheet and check the program's defaults (fades, crossfade, gap killer, repeat rules, request limits, rotation bands, equaliser bands, MP3 bitrates) and its fade curves and fader scale against it. Another test (`cargo test measured_fades`) plays a tone through a player and measures the volume the default fade out and fade in apply over time and how long they take, against the times, levels and S-Curve above. `cargo test measured_repeat` finds, minute by minute, when the song picker lets a song play again after its artist, title, track or album played, and compares that with the repeat rules above. `cargo test measured_crossfade` plays fading test tones through the crossfade detector and checks it starts the next song where the sound drops under -7 dB, keeps the overlap between 100 ms and 6 s, and skips crossfading on tracks of 65 s or less. `cargo test measured_gap` plays tones that fade in and out through the gap killer and checks it trims at -20 dB in front and -24 dB at the back, ignores a short click, and ends a song after 15 s of silence. `cargo test measured_rotation` checks which song each rotation mode picks from a set of songs with different weights, balances and play dates. `cargo test measured_request` sets up each reason a listener request can be refused and checks the answer code against the code list. Behaviour of the original while running was not measured.

## Rotation

| What | Value | Where it comes from |
|---|---|---|
| select mode 0 smWeighted | balance ascending, then weight descending  | function 0x5c0910, names at 0x645644 |
| select mode 1 smPriority | weight descending, then balance ascending  | function 0x5c0910, names at 0x645644 |
| select mode 2 smRandom | random pick  | function 0x5c0910, names at 0x645644 |
| select mode 3 smMRP | date played, newest first  | function 0x5c0910, names at 0x645644 |
| select mode 4 smLRP | date played, oldest first  | function 0x5c0910, names at 0x645644 |
| select mode 5 smMRPA | artist date played newest first, then date played oldest first  | function 0x5c0910, names at 0x645644 |
| select mode 6 smLRPA | artist date played oldest first, then date played oldest first  | function 0x5c0910, names at 0x645644 |
| select mode 7 smLemmingLogic | random one of modes 0,1,2,4,6  | function 0x5c0910, names at 0x645644 |
| queue song tries before giving up | 20 tries | function 0x77ce90 / 0x7a0ac8 |
| after giving up, DJ mode becomes | Play only Queue  | function 0x7a0ac8 |
| after giving up, this build instead plays | the music song heard longest ago (rules ignored), so a small library never goes silent  | *estimated* |
| on play, balance change | balance + 1/weight  | statement at 0x5ce370 (function 0x5cdef8) |
| on play, date stamps | song, plus every song with the same artist, title or album  | statements at 0x5ce420, 0x5ce46c, 0x5ce4b4 |
| weight reduction on play | 0.5 weight | window design resource TFRMLOGIC_CATEGORY, statement 0x6466ac |
| weight increase on request | 5 weight | window design resource TFRMLOGIC_CATEGORY, statement 0x64688c |
| minimum weight for simple weighted rotation | 10 weight | window design resource TFRMLOGIC_WEIGHTED, 0x6109b4 |
| simple weighted rotation picks randomly among best | 10 songs | function 0x61079c |
| default song weight | 50 weight | songlist table definition |
| Power hit weight from | 80 weight | function 0x6591c4 |
| Power hit weight below | 101 weight | function 0x6591c4 |
| Heavy rotation weight from | 60 weight | function 0x6591c4 |
| Heavy rotation weight below | 80 weight | function 0x6591c4 |
| Medium rotation weight from | 40 weight | function 0x6591c4 |
| Medium rotation weight below | 60 weight | function 0x6591c4 |
| Light rotation weight from | 20 weight | function 0x6591c4 |
| Light rotation weight below | 40 weight | function 0x6591c4 |
| Rare rotation weight from | 10 weight | function 0x6591c4 |
| Rare rotation weight below | 20 weight | function 0x6591c4 |
| No rotation weight from | 0 weight | function 0x6591c4 |
| No rotation weight below | 10 weight | function 0x6591c4 |
| weight set when dropped on a rotation band | (from + below) / 2  | function 0x65aa28 |
| weight balance reset | clamp weight 1..99, balance = 1/weight  | statements 0x7a1594-0x7a160c |
| default clockwheel | Cat['Tracks'] smLemmingLogic; Cat['Music (All)'] smLRPA; Cat['Music (All)'] smWeighted (all EnforceRules)  | text at 0x6461e4 |

## Repeat rules

| What | Value | Where it comes from |
|---|---|---|
| same artist not within | 120 minutes | window design resource TFRMPLAYLISTRULES, check in function 0x64c484 |
| same title not within | 240 minutes | window design resource TFRMPLAYLISTRULES, check in function 0x64c484 |
| same track not within | 240 minutes | window design resource TFRMPLAYLISTRULES, check in function 0x64c484 |
| same album not within | 60 minutes | window design resource TFRMPLAYLISTRULES, check in function 0x64c484 |
| also excluded | artists, albums and titles already queued, and the song on air  | function 0x64c484 |
| songs kept in queue | 0 songs | window design resource TFRMPLAYLISTRULES |

## Requests

| What | Value | Where it comes from |
|---|---|---|
| votes per viewer | 2 requests | window design resource TFRMREQUESTRULES |
| vote interval | 60 minutes | window design resource TFRMREQUESTRULES |
| daily limit | 10 requests | window design resource TFRMREQUESTRULES |
| request delay | 0 minutes | window design resource TFRMREQUESTRULES |
| where requests go | bottom of queue  | window design resource TFRMREQUESTRULES |
| web request port | 1221 port | window design resource TFRMHTTPHANDLER |
| web request address | /req/?songID=N&host=ADDRESS  | shipped web page script |
| code 200 | request OK  | function 0x649fec |
| code 600 | song offline  | function 0x649fec |
| code 601 | title recently played  | function 0x649fec |
| code 602 | artist recently played  | function 0x649fec |
| code 603 | title in queue  | function 0x649fec |
| code 604 | artist in queue  | function 0x649fec |
| code 605 | title in request list  | function 0x649fec |
| code 606 | artist in request list  | function 0x649fec |
| code 607 | album recently played  | function 0x649fec |
| code 608 | album in request list  | function 0x649fec |
| code 609 | track recently played  | function 0x649fec |
| code 610 | track in queue  | function 0x649fec |
| code 611 | track in request list  | function 0x649fec |
| code 612 | album in queue  | function 0x649fec |
| code 700 | invalid request  | function 0x649fec |
| code 701 | banned  | function 0x649fec |
| code 703 | song ID invalid  | function 0x649fec |
| code 704 | interval limit reached  | function 0x649fec |
| code 705 | daily limit reached  | function 0x649fec |
| code 706 | requests disabled  | function 0x649fec |
| code 707 | address not allowed  | function 0x649fec |
| code 708 | already requested  | function 0x649fec |

## Fading

| What | Value | Where it comes from |
|---|---|---|
| fade in enabled | True  | function 0x52f190 (restore defaults) |
| fade in time | 500 ms | function 0x52f190 (restore defaults) |
| fade in level | 80 % | function 0x52f190 (restore defaults) |
| fade in curve | S-Curve  | function 0x52f190 (restore defaults) |
| fade out enabled | True  | function 0x52f190 (restore defaults) |
| fade out time | 5000 ms | function 0x52f190 (restore defaults) |
| fade out level | 90 % | function 0x52f190 (restore defaults) |
| fade out curve | S-Curve  | function 0x52f190 (restore defaults) |
| crossfade mode | Auto detect (dB level)  | function 0x52f190 (restore defaults) |
| crossfade trigger | -7 dB | function 0x52f190 (restore defaults) |
| crossfade shortest | 100 ms | function 0x52f190 (restore defaults) |
| crossfade longest | 6000 ms | function 0x52f190 (restore defaults) |
| crossfade fixed point | -5000 ms | function 0x52f190 (restore defaults) |
| gap killer on | True  | function 0x52f190 (restore defaults) |
| song gain | 0 steps of 255 | function 0x52f190 (restore defaults) |
| do not fade tracks at or under | 65 seconds | function 0x7841e0 |
| curve linear | 100*t  | function 0x50e7ec |
| curve S-Curve | (cos(180*t - 180 for fade in) + 1) * 50  | function 0x50e6c0 |
| curve exponential | 100*t^4  | function 0x50e768 |
| level applied | level/100*curve + (100-level)  | functions 0x50e6c0, 0x50e768, 0x50e7ec |
| default curve | S-Curve  | function 0x50e84c |
| fade-out button time | 3000 ms | function 0x52e000 |
| crossfade detection window | 10 ms peak | *estimated* |

## Gap killer

| What | Value | Where it comes from |
|---|---|---|
| front trigger | -20 dB | window design resource TFRMGAPKILLER |
| back trigger | -24 dB | window design resource TFRMGAPKILLER |
| blip time | 10 ms | window design resource TFRMGAPKILLER |
| end song after silence of | 15 seconds | window design resource TFRMGAPKILLER |

## Players

| What | Value | Where it comes from |
|---|---|---|
| volume fader range | 350 steps | function 0x715ca0 |
| volume fader unity | 255 steps | functions 0x715ca0, 0x6f7144 (255 = 0 dB) |
| volume in dB | 20*log10(volume/255)  | functions 0x4d53f8, 0x438328 |
| pitch and tempo range | 25 +/- % | function 0x715ca0 |
| playing BPM | bpm*(tempo/100 + pitch/100 + 1)  | function 0x52e44c |
| BPM shown when | above 0 and below 225  | function 0x6f7144 |
| time display modes | CURRENT, REMAINING, TOTAL  | texts 0x7166b4-0x7166d8 |
| cue points | start, intro, outro, end, crossfade, fade, plus 10 named  | function 0x52d5f8 |
| master volume fader range | 255 steps | window design resource TFRMMASTERVOLUME |
| master volume start | 200 steps | window design resource TFRMMASTERVOLUME |

## Equaliser

| What | Value | Where it comes from |
|---|---|---|
| bands | 60 170 310 600 1k 3k 6k 12k 14k 16k Hz | window design resource TFRMEQ |
| range | 12 +/- dB | window design resource TFRMEQ |

## Processing (agc)

| What | Value | Where it comes from |
|---|---|---|
| gate level | -40 dB | shipped default preset |
| max gain | 20 dB | shipped default preset |
| bass frequency | 65 Hz | shipped default preset |
| bass gain | 6 dB | shipped default preset |
| expander level | 30 % | shipped default preset |
| expander threshold | -20 dB | shipped default preset |
| two-band drive | 3 dB | shipped default preset |
| two-band compressor threshold | -8 dB | shipped default preset |
| two-band compressor ratio | 4 :1 | shipped default preset |
| limiter threshold low | -9.2 dB | shipped default preset |
| limiter threshold high | -3 dB | shipped default preset |
| clipper level | -0.2 dB | shipped default preset |
| output level | 100 % | shipped default preset |

## Voice

| What | Value | Where it comes from |
|---|---|---|
| music fade | 1000 ms | function 0x5769a8 |
| music fade level | 80 % | function 0x5769a8 |
| music fade curve | S-Curve  | function 0x5769a8 |

## Sound effects

| What | Value | Where it comes from |
|---|---|---|
| buttons per page | 16 buttons | function 0x76d710 |
| volume range | 350 steps | function 0x76cff8 |

## Recovery

| What | Value | Where it comes from |
|---|---|---|
| max player idle time | 5 seconds | window design resource TFRMAUTORECOVERY |
| user response time | 5 seconds | window design resource TFRMAUTORECOVERY |
| enabled | True  | window design resource TFRMAUTORECOVERY |

## Scheduler

| What | Value | Where it comes from |
|---|---|---|
| actions | Load clockwheel, Add files to queue, Execute PAL script, Start/Stop encoders  | window design resource TFRMSCHEDULEACTION |
| days | Day, Monday..Sunday, Mon-Fri, Sat-Sun, Fri-Sun  | texts 0x6477c0-0x647868 |

## Streaming

| What | Value | Where it comes from |
|---|---|---|
| default server port | 8000 port | window design resource TFRMSHOUTCAST |
| default mount | /live  | window design resource TFRMICECAST |
| caption template | $combine$  | window design resource TFRMSHOUTCAST |
| MP3 bitrates | 8 16 24 32 40 48 56 64 80 96 112 128 144 160 192 224 256 320 kbps | window design resource TFRMMP3SETTINGS |
| formats offered here | MP3, AAC-LC (Windows encoder, 96-192 kbps, 44.1 or 48 kHz), Ogg Vorbis, WAVE archive  | *estimated* |
| MP3 bitrates of the original not offered here | 56 and 144 (the MP3 encoder used here cannot select them) kbps | window design resource TFRMMP3SETTINGS |

## Controls

| What | Value | Where it comes from |
|---|---|---|
| Ctrl+1 | Auto DJ  | window design resource TFOMDIGUI |
| Ctrl+2 | Play only Queue  | window design resource TFOMDIGUI |
| Ctrl+3 | Manual DJ  | window design resource TFOMDIGUI |
| F1 | Play  | window design resource TFOMDIGUI |
| F2 | Pause  | window design resource TFOMDIGUI |
| F3 | Stop  | window design resource TFOMDIGUI |
| F4 | Next  | window design resource TFOMDIGUI |
| Shift+F1 | Fade to Play  | window design resource TFOMDIGUI |
| Shift+F2 | Fade to Pause  | window design resource TFOMDIGUI |
| Shift+F4 | Fade to Next  | window design resource TFOMDIGUI |
| F5 F6 F7 | Desktop A, B, C  | window design resource TFOMDIGUI |
| F12 | Mute studio  | window design resource TFOMDIGUI |
| Ctrl+H | Hide/Show  | window design resource TFOMDIGUI |
| Ctrl+B | Backup  | window design resource TFOMDIGUI |

## Layout

| What | Value | Where it comes from |
|---|---|---|
| main window client size | 1272x880 px | default layout file 1280x934 |
| deck window size | 402x211 px | default layout file |
| desktop A windows | Deck A, Deck B, Aux 1, Crossfade, Sound FX, Voice FX, Voice Tracking, Queue, History, Playlist, statistics, volume  | default layout file |
| layout presets | 1280x934, 1024x720, 800x600  | texts 0x79e40c-0x79e434 |

## Output

| What | Value | Where it comes from |
|---|---|---|
| skip web output for songs under | 45 seconds | window design resource TFRMHTMOUPUT |
| stat polling interval | 30 seconds | *estimated* |
