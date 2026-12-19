# Changelog

What changed for somebody who uses Alpaca, newest first. It is written from the commit
messages, which is why those are conventional (`feat:`, `fix:`, `change:`). `docs:` and
`chore:` commits do not appear here.

## [0.18.0](https://github.com/mattijsf/alpaca/compare/v0.17.0...v0.18.0) (2026-12-19)


### New

* a modern skin's windows can sit apart on the player, as on Winamp's desktop ([#196](https://github.com/mattijsf/alpaca/issues/196)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* a phone's library lists scroll smoothly and can be flung ([#299](https://github.com/mattijsf/alpaca/issues/299)) ([22fece1](https://github.com/mattijsf/alpaca/commit/22fece1c528055ad0dd223efbc597d420d8271e5))
* add built-in Rust music sources to Android ([#322](https://github.com/mattijsf/alpaca/issues/322)) ([a7a5041](https://github.com/mattijsf/alpaca/commit/a7a50411bd8e6e990306a4dee921968ad0140333))
* add shared 120 Hz Compose Multiplatform mobile library UI ([#337](https://github.com/mattijsf/alpaca/issues/337)) ([e084f82](https://github.com/mattijsf/alpaca/commit/e084f8253f48a20b056b51ebdab2c34440fe772e))
* Alpaca's links go to alpaca.fm and plug-in links from it open the app ([#213](https://github.com/mattijsf/alpaca/issues/213)) ([1789e57](https://github.com/mattijsf/alpaca/commit/1789e575dc4a104386867e73d04ed28cf55d1b6c))
* android core library integrates built-in music sources and becomes the default ([#335](https://github.com/mattijsf/alpaca/issues/335)) ([52eef8e](https://github.com/mattijsf/alpaca/commit/52eef8e0e5f142232c7663a0a016f38e59e0b92a))
* **android:** add Signal with an inline queue, meters and effects ([#396](https://github.com/mattijsf/alpaca/issues/396)) ([838f87f](https://github.com/mattijsf/alpaca/commit/838f87f9775525a5d1fa3f37663f027feaec063f))
* **android:** keep the playing song in view in modern skin playlists ([#394](https://github.com/mattijsf/alpaca/issues/394)) ([2b52cc7](https://github.com/mattijsf/alpaca/commit/2b52cc77b9f42f9a872a344a537cb962a9bb2900))
* **android:** show installed source packs in the shared library ([#395](https://github.com/mattijsf/alpaca/issues/395)) ([031c981](https://github.com/mattijsf/alpaca/commit/031c981212c38e05ef9d0ecc3537884d5a72c379))
* classic skins are now drawn as Winamp draws them, with no switch to turn on ([#201](https://github.com/mattijsf/alpaca/issues/201)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* classic skins can be drawn as Winamp draws them, with a new renderer to try in Preferences ([#197](https://github.com/mattijsf/alpaca/issues/197)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* compact search caret blinks only while keyboard accepts input ([#327](https://github.com/mattijsf/alpaca/issues/327)) ([a619edd](https://github.com/mattijsf/alpaca/commit/a619edd4d0ba43deba82ddb3f997319ecc84584f))
* **connect:** LAN playback handoff and remote control ([#377](https://github.com/mattijsf/alpaca/issues/377)) ([31cb289](https://github.com/mattijsf/alpaca/commit/31cb289633f579dbb12d6fccc3922fbac3181ab9))
* **dsp:** add 24-band EQ plugin and rack fader-bank UI ([#376](https://github.com/mattijsf/alpaca/issues/376)) ([87b1110](https://github.com/mattijsf/alpaca/commit/87b1110b17aeb31330bdbd5a19f583e755d0d230))
* **eq:** back Winamp equalizer with built-in 10-band EQ DSP ([#389](https://github.com/mattijsf/alpaca/issues/389)) ([213da8f](https://github.com/mattijsf/alpaca/commit/213da8f3db7254ccf4b00ea004109775d343d5b7))
* **info:** cross-platform file info viewer/editor, Android skip & JNI hardening ([#371](https://github.com/mattijsf/alpaca/issues/371)) ([48cca7a](https://github.com/mattijsf/alpaca/commit/48cca7a5bdbf5edc4c40aead6734e8cbf04440e0))
* **ios:** scaffold thin iOS shell hosting AlpacaSharedUI and AlpacaMobileFFI ([#341](https://github.com/mattijsf/alpaca/issues/341)) ([83872f0](https://github.com/mattijsf/alpaca/commit/83872f09cac0b863f718b634a5040a03c89ce57f))
* mobile media library highlights playing track, uses overflow menu, and shows album info ([#328](https://github.com/mattijsf/alpaca/issues/328)) ([d265767](https://github.com/mattijsf/alpaca/commit/d2657673d34bd2d8177e4c3d0f05381c0ddfec09))
* mobile media library scrolls edge-to-edge with fast album rasterization, cached covers, and transitions ([#334](https://github.com/mattijsf/alpaca/issues/334)) ([0764040](https://github.com/mattijsf/alpaca/commit/07640406a387ed218137c71bf0095b2cd843b9db))
* mobile tracks show animated playing viz, 46dp covers, and long-press back to root ([#332](https://github.com/mattijsf/alpaca/issues/332)) ([a120a32](https://github.com/mattijsf/alpaca/commit/a120a32a4fc1eea384a98a5f1678eaf66d939339))
* **mobile:** add dev synth music source, pre-volume vis tap, About transition, and Android-parity EQ presets ([#358](https://github.com/mattijsf/alpaca/issues/358)) ([67c7600](https://github.com/mattijsf/alpaca/commit/67c76002f8860e6de381e69ae2f55cf53b802851))
* **mobile:** add museum shuffle, filters, readme and share Android context menu ([#351](https://github.com/mattijsf/alpaca/issues/351)) ([eee6e36](https://github.com/mattijsf/alpaca/commit/eee6e36e70554b5d04500bf13d9c25541d84d3d2))
* **mobile:** match Android Effects rack UI, signal-chain ordering, presets, and peak limiter ([#352](https://github.com/mattijsf/alpaca/issues/352)) ([8150a1d](https://github.com/mattijsf/alpaca/commit/8150a1d8d855c37857d5d1973e272d09b0e3d1a0))
* **mobile:** share About, TrackInfo, Rack badges, add Plugins/Player prefs and iOS OS polish ([#353](https://github.com/mattijsf/alpaca/issues/353)) ([8ba7eef](https://github.com/mattijsf/alpaca/commit/8ba7eef6d75abcb5f2c22000c61326eb31038f48))
* **mobile:** start album and artist playback from the library lists ([#379](https://github.com/mattijsf/alpaca/issues/379)) ([0db9e51](https://github.com/mattijsf/alpaca/commit/0db9e510f2616c7e6491557dbcca2426627fd552))
* **mobile:** wire alpaca-shelves smart lists, playlists, and live search (M4) ([#365](https://github.com/mattijsf/alpaca/issues/365)) ([9896a37](https://github.com/mattijsf/alpaca/commit/9896a37111ed30a81ee7b202ca5d58f4bbd9602b))
* modern skins can run on Alpaca's native engine, behind a switch in Preferences ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* modern skins run on Alpaca's native engine only ([#193](https://github.com/mattijsf/alpaca/issues/193)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* on Android Auto, your classic skin is drawn as the player draws it ([#204](https://github.com/mattijsf/alpaca/issues/204)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* share built-in music source settings UI across mobile platforms ([#338](https://github.com/mattijsf/alpaca/issues/338)) ([74f38d1](https://github.com/mattijsf/alpaca/commit/74f38d121d7660c29e1077f1a0aa6eb89d136fbf))
* show phone folders in the core-drawn Media Library on Android ([#323](https://github.com/mattijsf/alpaca/issues/323)) ([3b20317](https://github.com/mattijsf/alpaca/commit/3b20317a44acdec14132c6e4128a247b91028e21))
* skins in the museum and on the welcome screen are previewed as the player draws them ([#203](https://github.com/mattijsf/alpaca/issues/203)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* **skins:** add Folio for desktop and Android ([#397](https://github.com/mattijsf/alpaca/issues/397)) ([d0ad3a9](https://github.com/mattijsf/alpaca/commit/d0ad3a9f39f956e0afcb3bdc66c4b6a74d177add))
* **skin:** upgrade to walkit 1.0.0 and wire new engine features ([#373](https://github.com/mattijsf/alpaca/issues/373)) ([0633eaa](https://github.com/mattijsf/alpaca/commit/0633eaa89495e5cb944a4904496409259549ea1c))
* the app icon is an alpaca, on Android, Android Auto and the Mac ([85e56b7](https://github.com/mattijsf/alpaca/commit/85e56b72254a183dbbe4f7523cabbb423a5e7331))
* the bundled skins carry the alpaca where the bolt was ([85e56b7](https://github.com/mattijsf/alpaca/commit/85e56b72254a183dbbe4f7523cabbb423a5e7331))
* the home screen widget shows your classic skin as the player draws it ([#202](https://github.com/mattijsf/alpaca/issues/202)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* the icon is an alpaca seen from the front ([#215](https://github.com/mattijsf/alpaca/issues/215)) ([2466e52](https://github.com/mattijsf/alpaca/commit/2466e52d09500480f0d7ef68fc9b70317f90ef76))
* the icon is an alpaca wearing headphones ([#308](https://github.com/mattijsf/alpaca/issues/308)) ([5b613b5](https://github.com/mattijsf/alpaca/commit/5b613b50c871c90623242900a13b9555c398f4ec))
* the menu has one Media Library entry for every source ([#300](https://github.com/mattijsf/alpaca/issues/300)) ([15c1323](https://github.com/mattijsf/alpaca/commit/15c13239dda816c26605c91797bd018e0d58d171))
* the phone can show the library the core draws ([#297](https://github.com/mattijsf/alpaca/issues/297)) ([b54c6d1](https://github.com/mattijsf/alpaca/commit/b54c6d1344152db6f8ff2c7e87b3485b581401ea))
* the phone's library shows album covers ([#301](https://github.com/mattijsf/alpaca/issues/301)) ([1afc54f](https://github.com/mattijsf/alpaca/commit/1afc54fd72f2979cf83b20adb03ed040fb551caf))
* unify localization across desktop, Android, and iOS (en, de, fr, nl, zh-CN) ([#367](https://github.com/mattijsf/alpaca/issues/367)) ([4c29987](https://github.com/mattijsf/alpaca/commit/4c29987d76865915fc4dc81fe47ae54685961593))
* unify Preferences, Effects, Dialogs, and Online Skins on shared mobile UI ([#339](https://github.com/mattijsf/alpaca/issues/339)) ([e0a6d89](https://github.com/mattijsf/alpaca/commit/e0a6d89eefba9be6585030fc09ad6026c585fa68))
* with the new renderer, a classic skin keeps its menus, playlist marks, multi-row selection and the shade setting ([#199](https://github.com/mattijsf/alpaca/issues/199)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* with the new renderer, Alpaca's own skins are drawn as Winamp draws them too, in your wallpaper's colors ([#200](https://github.com/mattijsf/alpaca/issues/200)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))


### Changed

* the Android Auto app is called Alpaca Auto ([85e56b7](https://github.com/mattijsf/alpaca/commit/85e56b72254a183dbbe4f7523cabbb423a5e7331))
* the app is named Alpaca ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* the AVS presets that come with the app are the Alpaca pack, favorites kept ([85e56b7](https://github.com/mattijsf/alpaca/commit/85e56b72254a183dbbe4f7523cabbb423a5e7331))
* the bundled skins say Alpaca in the title bar ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* the intro track is called Alpaca Whippin' Intro ([85e56b7](https://github.com/mattijsf/alpaca/commit/85e56b72254a183dbbe4f7523cabbb423a5e7331))
* walkit classic and walkit modern replace the built-in skins ([#223](https://github.com/mattijsf/alpaca/issues/223)) ([2f59d8e](https://github.com/mattijsf/alpaca/commit/2f59d8e755af759b25bf62973a4c7ecbb097acbe))


### Fixed

* a classic skin the new renderer cannot draw gives way to Alpaca Dark until the next start ([#205](https://github.com/mattijsf/alpaca/issues/205)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* a library tab opens while another list is still loading ([#293](https://github.com/mattijsf/alpaca/issues/293)) ([a0c471e](https://github.com/mattijsf/alpaca/commit/a0c471e00ab0fac77a9a85ceace466edb08e69fc))
* **android:** fall back when a device has no system file or folder picker ([#369](https://github.com/mattijsf/alpaca/issues/369)) ([45c9227](https://github.com/mattijsf/alpaca/commit/45c922705dbf791113395540dfc22fdb9ff65550))
* **android:** heal restored playlist entries when media access is granted from modals ([#375](https://github.com/mattijsf/alpaca/issues/375)) ([4e746f2](https://github.com/mattijsf/alpaca/commit/4e746f2381adad46b87aaa927f3f1e1ea7b961fd))
* Double Size switched on earlier now fills the screen with your skin, and switches off again ([#208](https://github.com/mattijsf/alpaca/issues/208)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* holding a button or slider no longer pops up the menu ([#209](https://github.com/mattijsf/alpaca/issues/209)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* **mobile:** back AlpacaStrings with lazy arrays instead of a 332-arg constructor ([#370](https://github.com/mattijsf/alpaca/issues/370)) ([ec48063](https://github.com/mattijsf/alpaca/commit/ec48063f82da86da9ecfb33700e21f9837f106f4))
* **mobile:** keep skin windows anchored and unify all cross-platform UI onto AlpacaTokens ([#340](https://github.com/mattijsf/alpaca/issues/340)) ([38dde82](https://github.com/mattijsf/alpaca/commit/38dde82d8955259ef3be9314ff691e9a984b824e))
* modern skin windows are black where the skin draws nothing, and a stretched background reaches one pixel further, as in Winamp ([#194](https://github.com/mattijsf/alpaca/issues/194)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* modern skins that ask for Arial get the matching font on the phone too ([#180](https://github.com/mattijsf/alpaca/issues/180)) ([c6cd2c1](https://github.com/mattijsf/alpaca/commit/c6cd2c11807e24a6243e5a61487c9eb18efea026))
* **skin:** keep classic main window's upper bezel from grabbing the song ticker ([#378](https://github.com/mattijsf/alpaca/issues/378)) ([e38a473](https://github.com/mattijsf/alpaca/commit/e38a4732c1120f8c3428e3828bc0651714cf77f3))
* the core's JVM tests load the native library once ([#307](https://github.com/mattijsf/alpaca/issues/307)) ([11810af](https://github.com/mattijsf/alpaca/commit/11810af05e2c09c155d99e026ab2ad22e3b1abe9))
* the phone's library starts right under the status bar ([#302](https://github.com/mattijsf/alpaca/issues/302)) ([62a03f2](https://github.com/mattijsf/alpaca/commit/62a03f26e4d2c9246c426352308fe896899fc7ce))
* the skin's own visualizer rests while Milkdrop shows, as in Winamp ([#229](https://github.com/mattijsf/alpaca/issues/229)) ([e079af0](https://github.com/mattijsf/alpaca/commit/e079af045752724daf9d62789f3e27d26d233319))


### Faster

* **android:** show the app sooner and stay frozen in the background ([#390](https://github.com/mattijsf/alpaca/issues/390)) ([f43c936](https://github.com/mattijsf/alpaca/commit/f43c9368998be805a0d79cdc87b29fa2495d72aa))
* songs a search finds on Android come in the library's order ([#289](https://github.com/mattijsf/alpaca/issues/289)) ([02de1a7](https://github.com/mattijsf/alpaca/commit/02de1a76cfae9733ee2cf548d64682ccb98b4be4))

## [0.17.0](https://github.com/mattijsf/andamp/compare/v0.16.0...v0.17.0) (2026-10-30)


### New

* a long press on a modern skin's own menu opens it straight away ([#166](https://github.com/mattijsf/andamp/issues/166)) ([dd89abe](https://github.com/mattijsf/andamp/commit/dd89abef6bfcf505dc1b6ce6cd96f9b12769753d))
* a modern skin moves and resizes as a desktop window ([#171](https://github.com/mattijsf/andamp/issues/171)) ([4ea7f2c](https://github.com/mattijsf/andamp/commit/4ea7f2c548cfb5734108ef28d902ad4ea3fa6de5))
* a modern skin moves by a drag that starts on its buttons and menu bar too ([#168](https://github.com/mattijsf/andamp/issues/168)) ([0072795](https://github.com/mattijsf/andamp/commit/0072795be27a6916a89ee91056b7fa4ca821909f))
* a modern skin's menu bar opens the matching Alpaca menu ([#160](https://github.com/mattijsf/andamp/issues/160)) ([4241b0a](https://github.com/mattijsf/andamp/commit/4241b0a3e39091f1121c5e4e675482f368eae8d5))
* a modern skin's X stops the music and closes the player, as the classic X does ([#169](https://github.com/mattijsf/andamp/issues/169)) ([3b86667](https://github.com/mattijsf/andamp/commit/3b86667a18c13376e487c890b28f10ba8a983b71))
* open Winamp skins from a file manager or a download ([#115](https://github.com/mattijsf/andamp/issues/115)) ([18f5bb9](https://github.com/mattijsf/andamp/commit/18f5bb953e54cfe5e41811d0772bb647a74a2c60))
* Options has a Skin Settings menu with the settings a modern skin offers ([#158](https://github.com/mattijsf/andamp/issues/158)) ([8d191f8](https://github.com/mattijsf/andamp/commit/8d191f80b32148cf5f5dc61064feea57a0dc787f))
* Skin Settings opens a dialog with a modern skin's options grouped under headings ([#159](https://github.com/mattijsf/andamp/issues/159)) ([5044f34](https://github.com/mattijsf/andamp/commit/5044f34f8a3d11c76897086d21472ed74b032d26))
* the balance and preamp snap with a tick, in modern skins too ([#165](https://github.com/mattijsf/andamp/issues/165)) ([d9a667a](https://github.com/mattijsf/andamp/commit/d9a667a7bfaf4d2e05a01a5dcf00ade57f2ee866))
* wear Winamp modern skins (.wal), in beta ([#150](https://github.com/mattijsf/andamp/issues/150)) ([6f585fe](https://github.com/mattijsf/andamp/commit/6f585fed6db597d26bf89e89bd9e80f74f56b179))
* Winamp Modern's drawer shows the visualizer, and its Maximize fills the screen with it ([#170](https://github.com/mattijsf/andamp/issues/170)) ([1b58266](https://github.com/mattijsf/andamp/commit/1b58266cfd7e37769bfc0f005030fcd73ac28316))


### Fixed

* a modern skin's balance slider moves the sound left and right ([#163](https://github.com/mattijsf/andamp/issues/163)) ([ad4647a](https://github.com/mattijsf/andamp/commit/ad4647abf7ee5c8dd2b60900ba794bdfd35816b7))
* a modern skin's equalizer shows the preamp and bands in the right dB ([#162](https://github.com/mattijsf/andamp/issues/162)) ([8a63219](https://github.com/mattijsf/andamp/commit/8a63219518dbad108f195c218138d728bc14c02b))
* modern skins that ask for Arial get a font with the same widths ([#172](https://github.com/mattijsf/andamp/issues/172)) ([123d84e](https://github.com/mattijsf/andamp/commit/123d84eaea4962f607c5af7eabe3b488ba204a73))
* pick a skin for the home screen widget in Preferences ([#113](https://github.com/mattijsf/andamp/issues/113)) ([3dfe252](https://github.com/mattijsf/andamp/commit/3dfe252a582ce493d3fdbb1d53000c69e82e3747))
* picking a Winamp modern skin now says why it can't be added ([#96](https://github.com/mattijsf/andamp/issues/96)) ([ae71efa](https://github.com/mattijsf/andamp/commit/ae71efaa110723a464602c05d74eb4b693360a0d))
* the floating player plays on the first tap of Play ([#138](https://github.com/mattijsf/andamp/issues/138)) ([154a4f9](https://github.com/mattijsf/andamp/commit/154a4f9a7c4f06b94b685f9c9dc33cd44ca47f24))
* the O button's Skins menu loads a skin and opens the museum again ([#161](https://github.com/mattijsf/andamp/issues/161)) ([67e3621](https://github.com/mattijsf/andamp/commit/67e3621c0a7f48cc7fe138e06da891c39f048705))
* the volume slider shows the right level after switching between Bluetooth and the speaker ([#142](https://github.com/mattijsf/andamp/issues/142)) ([3c93dac](https://github.com/mattijsf/andamp/commit/3c93dac7c0a613b02e6a7688ad2681b8b3ec046f))
* Winamp Modern's Options tab shows its settings pages ([#164](https://github.com/mattijsf/andamp/issues/164)) ([ebb69a1](https://github.com/mattijsf/andamp/commit/ebb69a17d881bfd00d61281b862d06c386374808))

## [0.16.0](https://github.com/mattijsf/andamp/compare/v0.15.0...v0.16.0) (2026-10-21)


### New

* One library for all your music: the songs on your phone and on your music servers, together. If a song is in both places, Alpaca plays the one on your phone ([#80](https://github.com/mattijsf/andamp/issues/80))
* Browse by folder or by genre, on your phone and on your music server ([#85](https://github.com/mattijsf/andamp/issues/85)) ([#93](https://github.com/mattijsf/andamp/issues/93))
* See what you added lately and what you play most ([#81](https://github.com/mattijsf/andamp/issues/81))
* Sort albums, jump from a song to its album or artist, and play a whole album or artist in one tap ([#83](https://github.com/mattijsf/andamp/issues/83))
* Select several songs at once ([#85](https://github.com/mattijsf/andamp/issues/85))
* The library opens faster, even without a connection, and remembers where you were in each tab. Search now finds artists and albums too ([#79](https://github.com/mattijsf/andamp/issues/79)) ([#77](https://github.com/mattijsf/andamp/issues/77)) ([#78](https://github.com/mattijsf/andamp/issues/78))
* The library can use your skin's font, just like the playlist, and you choose how songs are shown ([#76](https://github.com/mattijsf/andamp/issues/76)) ([#86](https://github.com/mattijsf/andamp/issues/86))
* A small logo next to each song, album and playlist shows where it comes from. The source menu shows them too ([#82](https://github.com/mattijsf/andamp/issues/82)) ([#87](https://github.com/mattijsf/andamp/issues/87)) ([#89](https://github.com/mattijsf/andamp/issues/89)) ([#90](https://github.com/mattijsf/andamp/issues/90))
* Mark visualizer presets as favorites and preview one before you pick it. If a preset won't load, Alpaca tells you why ([#74](https://github.com/mattijsf/andamp/issues/74))
* The App info page in Android's settings now opens Alpaca's settings ([#67](https://github.com/mattijsf/andamp/issues/67))


### Fixed

* Preferences and the preset screen now close with a back arrow instead of Done ([#75](https://github.com/mattijsf/andamp/issues/75))
* Mono songs no longer show as stereo ([#57](https://github.com/mattijsf/andamp/issues/57))
* With some skins, the clock flickered to 00:00 while paused ([#91](https://github.com/mattijsf/andamp/issues/91))
* A broken AVS preset no longer comes back after you switch apps ([#69](https://github.com/mattijsf/andamp/issues/69))
* The visualizer window no longer flashes your wallpaper when it opens ([#72](https://github.com/mattijsf/andamp/issues/72))
* Plug-in links from the website now open the right page in Preferences ([#73](https://github.com/mattijsf/andamp/issues/73))
* Song titles line up next to the source logos ([#88](https://github.com/mattijsf/andamp/issues/88))
* Alpaca no longer lists a notifications permission it never used ([#92](https://github.com/mattijsf/andamp/issues/92))


### Faster

* Saved playlists open without freezing the library ([#70](https://github.com/mattijsf/andamp/issues/70))

## [0.15.0](https://github.com/mattijsf/andamp/compare/v0.14.0...v0.15.0) (2026-10-12)


### New

* Alpaca can be read in Dutch, German and French ([#55](https://github.com/mattijsf/andamp/issues/55)) ([3c15c17](https://github.com/mattijsf/andamp/commit/3c15c1780e830b43bb0546f5fd7d9fdb2423620c))
* Alpaca can be read in Simplified Chinese ([#53](https://github.com/mattijsf/andamp/issues/53)) ([7dfe2d7](https://github.com/mattijsf/andamp/commit/7dfe2d7825a18254320b42c21ba180f679f07704))

## [0.14.0](https://github.com/mattijsf/andamp/compare/v0.13.0...v0.14.0) (2026-10-12)


### New

* Alpaca shows up in Android Auto, with the playlist to pick a song from ([#50](https://github.com/mattijsf/andamp/issues/50)) ([b40d325](https://github.com/mattijsf/andamp/commit/b40d325d19346ca7bfd4b6100b393a9e18ae0924))
* Preferences look like the phone's Settings app, and a music source shows its app's icon ([#49](https://github.com/mattijsf/andamp/issues/49)) ([3e716c7](https://github.com/mattijsf/andamp/commit/3e716c7e453965bfb5b6485ebc5463378fde9869))
* the playlist is written in the skin's own letters, and list rows can be made taller for easier tapping ([#47](https://github.com/mattijsf/andamp/issues/47)) ([189e275](https://github.com/mattijsf/andamp/commit/189e275dd5603737abb26b9021ce2fbb9ad9c646))

## [0.13.0](https://github.com/mattijsf/andamp/compare/v0.12.1...v0.13.0) (2026-10-11)


### New

* turn the phone sideways and the player turns with it, with its own window layout each way ([#42](https://github.com/mattijsf/andamp/issues/42)) ([a73b13b](https://github.com/mattijsf/andamp/commit/a73b13bc52234f3d7b42e0ab414342b9e8c83d9a))

## [0.12.1](https://github.com/mattijsf/andamp/compare/v0.12.0...v0.12.1) (2026-10-11)


### Fixed

* a skin search no longer looks capped at 160 results ([#40](https://github.com/mattijsf/andamp/issues/40)) ([98e936f](https://github.com/mattijsf/andamp/commit/98e936f800fdee3ef2f6fb879fe7c68f2939c55b))
* the playlist follows the song that is playing ([#39](https://github.com/mattijsf/andamp/issues/39)) ([fc3eda8](https://github.com/mattijsf/andamp/commit/fc3eda8d872a56496414fc56213f7c2d9cd793e7))

## [0.12.0](https://github.com/mattijsf/andamp/compare/v0.11.1...v0.12.0) (2026-10-11)


### New

* AVS runs fifteen plug-in effects, and presets with pictures and text ([#37](https://github.com/mattijsf/andamp/issues/37)) ([68c1b23](https://github.com/mattijsf/andamp/commit/68c1b2311a814e0687edfac646118e99bb7b0ba1))
* AVS runs Winamp's own presets, with eight more effects ([#34](https://github.com/mattijsf/andamp/issues/34)) ([2f98e35](https://github.com/mattijsf/andamp/commit/2f98e3527e393b357eebb498a802b69ea1adf64b))
* the AVS window says when a preset has effects it cannot show ([#36](https://github.com/mattijsf/andamp/issues/36)) ([efbc590](https://github.com/mattijsf/andamp/commit/efbc590de438697ea68762ca8f6b2bc2092c2a63))


### Fixed

* a bitrate above 999 kbps no longer runs into its label ([#33](https://github.com/mattijsf/andamp/issues/33)) ([156a909](https://github.com/mattijsf/andamp/commit/156a90930dae5843c50c07f54c68a75cea656b79))
* a folder with more than 500 songs is added whole ([#30](https://github.com/mattijsf/andamp/issues/30)) ([bceea3f](https://github.com/mattijsf/andamp/commit/bceea3f072a626277dfdc552d1af8f2bb6ec392a))
* a skin opened in the museum fits a tablet's screen ([#25](https://github.com/mattijsf/andamp/issues/25)) ([376092e](https://github.com/mattijsf/andamp/commit/376092e4348cd77d82608e56ac1428a6563044f9))
* more MilkDrop presets draw as they should, with projectM 4.1.8 ([#35](https://github.com/mattijsf/andamp/issues/35)) ([e0d1feb](https://github.com/mattijsf/andamp/commit/e0d1febff4542621ce60f97e8e1d054e3a7efa6d))
* the equalizer comes back as you left it after closing the app ([#32](https://github.com/mattijsf/andamp/issues/32)) ([eb0eba3](https://github.com/mattijsf/andamp/commit/eb0eba3edbd6ec8aa529315fb10dcc7c38590f75))

## [0.11.1](https://github.com/mattijsf/andamp/compare/v0.11.0...v0.11.1) (2026-10-09)


### Fixed

* Always On Top no longer crashes the player ([#26](https://github.com/mattijsf/andamp/issues/26)) ([97aa5b0](https://github.com/mattijsf/andamp/commit/97aa5b0df43384a5cf48b29a560740ad4e8085ae))

## [0.11.0](https://github.com/mattijsf/andamp/compare/v0.10.0...v0.11.0) (2026-10-09)


### New

* leave a tip from Preferences &gt; Support Alpaca ([#17](https://github.com/mattijsf/andamp/issues/17)) ([55c235a](https://github.com/mattijsf/andamp/commit/55c235aed839944c85edb7ec08a12508e1be921b))
* music from the phone's storage plays even when Alpaca can no longer read its folder ([#24](https://github.com/mattijsf/andamp/issues/24)) ([d2ed725](https://github.com/mattijsf/andamp/commit/d2ed725a8034fea6046000473763bf6a67dcb8b8))


### Fixed

* a paused track from a source no longer keeps the phone's processor busy ([#22](https://github.com/mattijsf/andamp/issues/22)) ([1cafc5f](https://github.com/mattijsf/andamp/commit/1cafc5f92a124424f2d3fa72b92bf1adb8c12871))
* a saved list or a bookmark keeps playing after you play something else ([#24](https://github.com/mattijsf/andamp/issues/24)) ([8c2f168](https://github.com/mattijsf/andamp/commit/8c2f1686d96a8ffa500ceed8cb5a3ce2ed064c9b))
* Next and Previous follow shuffle ([#23](https://github.com/mattijsf/andamp/issues/23)) ([6de9e4a](https://github.com/mattijsf/andamp/commit/6de9e4a9511c667130a43392feab8378aca38572))
* the visualizers move with the music a source plays, not ahead of it ([#22](https://github.com/mattijsf/andamp/issues/22)) ([3855255](https://github.com/mattijsf/andamp/commit/3855255bb576076df4185d91a6729ba0139e3750))
* the visualizers move with the music you hear, not ahead of it ([#21](https://github.com/mattijsf/andamp/issues/21)) ([5dc127f](https://github.com/mattijsf/andamp/commit/5dc127f8a4a8007f1d0819fa6f41b179fc3e9e1c))

## [0.10.0](https://github.com/mattijsf/andamp/compare/v0.9.0...v0.10.0) (2026-10-07)


### New

* delete a saved list, from the library's LISTS tab or from LIST &gt; LOAD LIST ([#18](https://github.com/mattijsf/andamp/issues/18)) ([e6a22f2](https://github.com/mattijsf/andamp/commit/e6a22f2ecbc93ff8cb5b37bb40c614daaa20b58a))


### Fixed

* a music source installed while the player was in the background shows up without a reinstall ([#14](https://github.com/mattijsf/andamp/issues/14)) ([302a492](https://github.com/mattijsf/andamp/commit/302a492ea27459ce4cc7e7564372ce4cdb5a7422))
* Always On Top no longer crashes the player on Android 8, 9 and 10 ([#12](https://github.com/mattijsf/andamp/issues/12)) ([2828f37](https://github.com/mattijsf/andamp/commit/2828f3792aa470e2040431d5eae6d8d5ce678c95))
* large album covers and oversized skin pictures no longer use up the phone's memory ([#13](https://github.com/mattijsf/andamp/issues/13)) ([aeaa770](https://github.com/mattijsf/andamp/commit/aeaa7700b9a38e31b5086f439a550849b0c56d36))
* the widget menu and the floating player use the whole screen on every Android version ([#11](https://github.com/mattijsf/andamp/issues/11)) ([e4868fd](https://github.com/mattijsf/andamp/commit/e4868fd51c06f53ac49bc232a2273d0f8d01e676))

## [0.9.0](https://github.com/mattijsf/andamp/compare/v0.8.0...v0.9.0) (2026-10-06)


### New

* the D in the clutter bar fills the screen with the player (Double Size) ([#8](https://github.com/mattijsf/andamp/issues/8)) ([3bf3619](https://github.com/mattijsf/andamp/commit/3bf3619c1a24e413563b54c694e9a183c2201002))

## [0.8.0](https://github.com/mattijsf/andamp/compare/v0.7.2...v0.8.0) (2026-10-05)


### New

* install effect plug-ins from andamp.nl ([#6](https://github.com/mattijsf/andamp/issues/6)) ([ab7653e](https://github.com/mattijsf/andamp/commit/ab7653ecef64005fad0a54d53c4fd383baf3461f))

## [0.7.2](https://github.com/mattijsf/andamp/compare/v0.7.1...v0.7.2) (2026-10-02)


### Fixed

* show when a source needs a newer Alpaca, and the right kbps for untagged and 144 kbit/s mp3 files ([#2](https://github.com/mattijsf/andamp/issues/2)) ([b70d8a2](https://github.com/mattijsf/andamp/commit/b70d8a25cdbd3b07755b0d17921df046bd7becf6))

## 0.7.1

- The first release from this repository.
