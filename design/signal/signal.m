// SPDX-License-Identifier: GPL-3.0-or-later
// One layout. Targets use Walkit's frame clock and stop at rest.
Global Group root, playing, queue, mixer, browser, ribbon, deck, navigation;
Global Group sleeve, tools, headline, header, captions;
Global Button optionsVolume, nowKey, queueKey, dspKey, libraryKey, returnKey, openLibrary;
Global Button playKey, pauseKey, miniPlay, miniPause, soundKey, closeKey, emptyKey;
Global GuiObject marker, details;
Global Text song, artist, record, miniSong, miniArtist;
Global int width, height, page, expanded, running, empty;


Global Group art, scope, meter;
Global GuiObject plug, indicator, held, tracks, effects;
Global Button tracksKey, effectsKey;
Global Text formatLine, percent;
Global Button visKey, scopeKey, artKey, louder, softer;
Global Timer cadence, startup;
Global int inlinePanels;
Global int lastDisplay;
Global int view, peak, ticks, decay, lastLevel, startY, initialVolume, adjusting, moved;
Global String lastFormat, lastTitle;
Global int hasArtist, hasAlbum, lastRows;
Global int wideMode, toolsTop, timeLeft;
Global GuiObject elapsedTime, leftTime;
Global Button timeKey, thumbKey, formatKey, scopeSwap;

// The title and artist never move as decoder information comes and goes.
// A release gets its own ticker. Only the technical line follows the last tag.
Function int arrangeHeadline(int hasFormat) {
    int rows = 4 * hasAlbum + 2 * hasArtist + hasFormat;
    if (rows == lastRows) { return 0; }
    lastRows = rows;
    int y = 26;
    if (hasArtist) { artist.show(); y = y + 18; }
    else { artist.hide(); }
    if (hasAlbum) {
        record.setXmlParam("y", System.integerToString(y));
        record.show();
        y = y + 18;
    } else { record.hide(); }
    formatLine.setXmlParam("y", System.integerToString(y));
    formatKey.setXmlParam("y", System.integerToString(y));
    if (hasFormat) { formatKey.show(); } else { formatKey.hide(); }
    return 0;
}

Function int readout() {
    String value = System.strupper(System.getDecoderName(System.getPlayItemString()));
    int bits = System.stringToInteger(System.getPlayItemMetadataString("bitrate")) / 1000;
    int rate = System.stringToInteger(System.getPlayItemMetadataString("srate")) / 1000;
    int hz = System.stringToInteger(System.getPlayItemMetadataString("alpaca.sample_rate_hz"));
    String info = System.getSongInfoText();
    String channels = System.getToken(info, " ", 1);
    // Winamp may supply a full decoder plug-in description and kbps only in SONGINFO.
    if (System.strsearch(value, "NULLSOFT ") == 0) {
        value = System.strupper(System.getExtension(System.getPlayItemString()));
        if (info != "" && bits == 0 && rate == 0) {
            value = value + "   " + info;
            channels = "";
        }
    }
    if (value == "UNKNOWN" || value == "NONE") { value = ""; }
    if (bits > 0) {
        if (value != "") { value = value + "   "; }
        value = value + System.integerToString(bits) + " kbps";
    }
    if (rate > 0 || hz > 0) {
        if (value != "") { value = value + "   "; }
        if (hz > 0) {
            if (hz % 1000 == 0) { value = value + System.integerToString(hz / 1000) + " kHz"; }
            else {
                if (hz % 100 == 0) { value = value + System.floatToString(hz / 1000.0, 1) + " kHz"; }
                else { value = value + System.integerToString(hz) + " Hz"; }
            }
        }
        else { value = value + "~" + System.integerToString(rate) + " kHz"; }
    }
    if (value != "" && channels != "") { value = value + "   " + System.strupper(channels); }
    if (empty) { value = ""; }
    arrangeHeadline(value != "");
    if (value == "" && !empty && !hasAlbum) {
        int count = System.getPlaylistLength();
        int at = System.getPlaylistIndex() + 1;
        if (count > 1 && at > 0 && at <= count) {
            value = "Queue   " + System.integerToString(at) + " / " + System.integerToString(count);
        }
    }
    if (lastFormat != value) {
        lastFormat = value;
        formatLine.setText(value);
    }
    return 0;
}

// A mark on the knob follows host, hardware and skin volume changes.
Function int knob(int v) {
    double angle = (v / 255.0 - 0.5) * 4.712389;
    int x = 371 + 24 * System.sin(angle);
    int y = 206 - 24 * System.cos(angle);
    indicator.setXmlParam("x", System.integerToString(x - 3));
    indicator.setXmlParam("y", System.integerToString(y - 3));
    percent.setText(System.integerToString((100*v + 127) / 255) + "%");
    return 0;
}

Function int setLevel(int v) {
    if (v < 0) { v = 0; }
    if (v > 255) { v = 255; }
    System.setVolume(v);
    knob(v);
    return 0;
}

// The input is a pair of amplitude peaks from 0 to 255. A linked readout
// also works for hosts that feed the same mono tap to both sides.
Function int level(int amplitude) {
    int step = 0;
    if (amplitude > 0) {
        step = 48 + 20 * System.log10(amplitude / 255.0);
        if (step < 1) { step = 1; }
        if (step > 48) { step = 48; }
    }
    if (step != lastLevel) {
        if (step == 0) { meter.hide(); }
        else { meter.setXmlParam("w", System.integerToString(5 * step)); meter.show(); }
        lastLevel = step;
    }
    int previous = peak;
    if (step >= peak) { peak = step; decay = 13; }
    else {
        if (decay > 0) { decay = decay - 1; }
        else { peak = peak - 1; }
    }
    if (peak == 0) { held.hide(); }
    else if (peak != previous) {
        held.setXmlParam("x", System.integerToString(12 + 5 * peak));
        held.show();
    }
    return 0;
}

Function int clockState() {
    if (running && page == 0) { cadence.start(); }
    else {
        cadence.stop();
        peak = 0;
        level(0);
    }
    return 0;
}

cadence.onTimer() {
    int l = System.getLeftVuMeter();
    int r = System.getRightVuMeter();
    if (r > l) { l = r; }
    level(l);
    ticks = ticks + 1;
    if (ticks >= 24) { ticks = 0; readout(); }
}

Function int choose(int mode) {
    if (mode != 0) { lastDisplay = mode; }
    view = mode;
    visKey.setActivated(mode == 0);
    scopeKey.setActivated(mode == 1);
    artKey.setActivated(mode == 2);
    tracksKey.setActivated(mode == 3);
    effectsKey.setActivated(mode == 4);
    if (mode == 0) { plug.show(); } else { plug.hide(); }
    if (mode == 1) { scope.show(); } else { scope.hide(); }
    if (mode == 2) { art.show(); } else { art.hide(); }
    if (mode == 3) { tracks.show(); } else { tracks.hide(); }
    if (mode == 4) { effects.show(); } else { effects.hide(); }
    System.setPrivateInt("signal", "display", mode);
    return 0;
}

Function int playback(int on) {
    running = on;
    if (running) {
        playKey.hide();
        pauseKey.show();
        miniPlay.hide();
        miniPause.show();
    } else {
        pauseKey.hide();
        playKey.show();
        miniPause.hide();
        miniPlay.show();
    }
    clockState();
    return 0;
}

Function int enter(GuiObject item, int y) {
    item.cancelTarget();
    item.setAlpha(60);
    item.setXmlParam("y", System.integerToString(y + 12));
    item.setTargetY(y);
    item.setTargetA(255);
    item.setTargetSpeed(0.22);
    item.gotoTarget();
    return 0;
}


Function int settle(GuiObject item) {
    item.cancelTarget();
    item.setAlpha(255);
    return 0;
}

Function int fit(int wide, int high) {
    width = wide;
    height = high;
    int left = (wide - 432) / 2;
    wideMode = wide >= 864;
    int visualW = wide;
    int visualH = high - 416;
    int navX = left;
    int playerX = left;
    int playerY = high - 366;
    int miniW = wide;
    int mixerH = high - 140;
    if (wideMode) {
        visualW = wide - 432;
        visualH = high - 50;
        playerX = wide - 432;
        playerY = (high - 316) / 2;
        navX = playerX;
        miniW = playerX;
        mixerH = high - 74;
    }
    // A very short split-screen window only has room for the full list pages.
    if (visualH < 160 && view > 2) { choose(2); }
    int size = visualH - 8;
    if (size > visualW - 16) { size = visualW - 16; }
    settle(captions);
    settle(headline);
    settle(ribbon);
    settle(tools);
    settle(queue);
    // Native gen_ff reapplies XML geometry after resize(). Change the parent-relative
    // values themselves, including the positions of partially animated groups.
    headline.setXmlParam("y", "46");
    root.findObject("bank").setXmlParam("x", System.integerToString((wide - 360) / 2));
    playing.setXmlParam("w", System.integerToString(visualW));
    playing.setXmlParam("h", System.integerToString(visualH));
    sleeve.setXmlParam("x", System.integerToString((visualW - 16 - size)/2));
    sleeve.setXmlParam("y", System.integerToString((visualH - 8 - size)/2));
    sleeve.setXmlParam("w", System.integerToString(size));
    sleeve.setXmlParam("h", System.integerToString(size));

    deck.setXmlParam("x", System.integerToString(playerX));
    deck.setXmlParam("y", System.integerToString(playerY));
    navigation.setXmlParam("x", System.integerToString(navX));
    navigation.setXmlParam("y", System.integerToString(high - 66));
    ribbon.setXmlParam("y", System.integerToString(mixerH));
    ribbon.setXmlParam("w", System.integerToString(miniW));
    toolsTop = playerY + 4;
    tools.setXmlParam("x", System.integerToString(playerX + 52));
    tools.setXmlParam("y", System.integerToString(toolsTop));
    queue.setXmlParam("w", System.integerToString(wide));
    queue.setXmlParam("h", System.integerToString(mixerH));
    browser.setXmlParam("w", System.integerToString(wide));
    browser.setXmlParam("h", System.integerToString(mixerH));
    mixer.setXmlParam("w", System.integerToString(wide));
    mixer.setXmlParam("h", System.integerToString(mixerH));
    openLibrary.setXmlParam("x", System.integerToString((wide - 208) / 2));
    openLibrary.setXmlParam("y", System.integerToString((mixerH - 48) / 2));
    return 0;
}

Function int showTools(int on) {
    expanded = on;
    soundKey.setActivated(on);
    if (on) {
        tools.show();
        enter(tools, toolsTop);
    } else {
        tools.hide();
    }
    return 0;
}

Function int selectPage(int next) {
    if (next == page) { return 0; }
    int animate = page >= 0;
    showTools(0);
    if (next == 0) {
        header.show();
        playing.show();
        deck.show();
        ribbon.hide();
        if (animate) { enter(headline, 46); }
    } else {
        header.hide();
        playing.hide();
        deck.hide();
        ribbon.show();
        if (page == 0) { enter(ribbon, mixer.getHeight()); }
    }
    if (next == 1) { browser.show(); } else { browser.hide(); }
    if (next == 2) {
        queue.show();
    } else { queue.hide(); }
    if (next == 3) {
        mixer.show();
    } else { mixer.hide(); }
    nowKey.setActivated(next == 0);
    libraryKey.setActivated(next == 1);
    queueKey.setActivated(next == 2);
    dspKey.setActivated(next == 3);
    marker.cancelTarget();
    if (animate) {
        marker.setTargetX(43 + next * 108);
        marker.setTargetSpeed(0.24);
        marker.gotoTarget();
        System.setPrivateInt("signal", "page", next);
    } else {
        marker.setXmlParam("x", System.integerToString(43 + next * 108));
    }
    page = next;
    clockState();
    return 0;
}

Function int showRemaining(int on) {
    timeLeft = on;
    if (timeLeft) { elapsedTime.hide(); leftTime.show(); }
    else { leftTime.hide(); elapsedTime.show(); }
    return 0;
}

Function int refresh() {
    String title = System.getPlayItemMetadataString("title");
    String by = System.getPlayItemMetadataString("artist");
    String album = System.getPlayItemMetadataString("album");
    if (title == "") { title = System.getPlayItemDisplayTitle(); }
    empty = title == "" || title == "Alpaca";
    if (empty) {
        title = "Choose music";
        by = "Browse your library";
        album = "";
        details.hide();
        emptyKey.show();
    } else {
        emptyKey.hide();
        details.show();
    }
    hasArtist = by != "";
    hasAlbum = album != "";
    record.setText(album);
    song.setText(title);
    artist.setText(by);
    miniSong.setText(title);
    miniArtist.setText(by);
    int changed = lastTitle != "" && lastTitle != title;
    lastTitle = title;
    readout();
    return changed;
}

System.onScriptLoaded() {
    root = System.getScriptGroup();
    playing = root.findObject("playing");
    header = root.findObject("header");
    queue = root.findObject("queue");
    mixer = root.findObject("mixer");
    browser = root.findObject("alpaca.library.inline");
    ribbon = root.findObject("ribbon");
    deck = root.findObject("deck");
    navigation = root.findObject("navigation");
    sleeve = root.findObject("sleeve");
    headline = root.findObject("headline");
    captions = root.findObject("captions");
    tools = root.findObject("tools");
    details = root.findObject("details");
    timeKey = root.findObject("time.swap");
    elapsedTime = root.findObject("elapsed");
    leftTime = root.findObject("left");
    thumbKey = root.findObject("thumb.art");
    formatKey = root.findObject("stream.dsp");
    scopeSwap = root.findObject("scope.swap");
    emptyKey = root.findObject("empty");
    marker = root.findObject("indicator");
    openLibrary = root.findObject("full.library");
    nowKey = root.findObject("tab.now");
    libraryKey = root.findObject("tab.library");
    queueKey = root.findObject("tab.queue");
    dspKey = root.findObject("tab.eq");
    returnKey = root.findObject("return.player");
    playKey = root.findObject("play");
    pauseKey = root.findObject("pause");
    miniPlay = root.findObject("mini.play");
    miniPause = root.findObject("mini.pause");
    soundKey = root.findObject("sound");
    optionsVolume = root.findObject("options.volume");
    closeKey = root.findObject("dismiss");
    song = root.findObject("title");
    artist = root.findObject("artist");
    record = root.findObject("albumname");
    miniSong = root.findObject("mini.title");
    miniArtist = root.findObject("mini.artist");
    if (System.getPrivateInt("alpaca", "ratings", 0)) {
        root.findObject("balance").resize(8, 78, 220, 44);
        root.findObject("crossfade").show();
    }
    art = root.findObject("art");
    scope = root.findObject("scope");
    plug = root.findObject("visualizer");
    tracks = root.findObject("player.tracks");
    effects = root.findObject("player.effects");
    tracksKey = root.findObject("source.tracks");
    effectsKey = root.findObject("source.effects");
    meter = root.findObject("meter.live");
    held = root.findObject("held");
    lastLevel = -1;
    indicator = root.findObject("pointer");
    percent = root.findObject("percent");
    formatLine = root.findObject("stream.details");
    lastRows = -1;
    visKey = root.findObject("source.vis");
    scopeKey = root.findObject("source.scope");
    artKey = root.findObject("source.art");
    louder = root.findObject("louder");
    softer = root.findObject("softer");
    cadence = new Timer;
    cadence.setDelay(40);
    page = -1;
    running = System.getStatus() == 1;
    fit(root.getWidth(), root.getHeight());
    playback(running);
    knob(System.getVolume());
    lastDisplay = 2;
    int saved = System.getPrivateInt("signal", "display", 2);
    if (saved < 0 || saved > 4 || (saved > 2 && playing.getHeight() < 160)) { saved = 2; }
    choose(saved);
    showRemaining(System.getPrivateInt("signal", "remaining", 0) == 1);
    int lastPage = System.getPrivateInt("signal", "page", 0);
    if (lastPage < 0 || lastPage > 3) { lastPage = 0; }
    startup = new Timer;
    startup.setDelay(300);
    startup.start();
    selectPage(lastPage);
    refresh();
}
// Host commands stay in MAKI: the skin alone owns its tab order and display choice.
System.onKeyDown(String key) {
    if (key == "alpaca.metadata.changed") { refresh(); }
    if (key == "alpaca.vis.show") { selectPage(0); choose(0); }
    if (key == "alpaca.vis.hide" && view == 0) { choose(lastDisplay); }
    // Alpaca announces the inline player surfaces after loading the script.
    if (key == "alpaca.scope.ready") {
        inlinePanels = 1;
        startup.stop();
        root.findObject("scope.basic").hide();
        root.findObject("bank").hide();
        root.findObject("native.ml").hide();
        openLibrary.show();
    }
}
root.onResize(int x, int y, int w, int h) { fit(w, h); }
System.onPlay() { playback(1); refresh(); }
System.onResume() { playback(1); readout(); }
System.onPause() { playback(0); readout(); }
System.onStop() { playback(0); readout(); }
System.onInfoChange(String info) { refresh(); }
System.onTitleChange(String name) {
    int changed = refresh();
    // Starting the displayed track may announce the same title a second time.
    if (page == 0 && changed) {
        captions.cancelTarget();
        captions.setAlpha(152);
        captions.setTargetA(255);
        captions.setTargetSpeed(0.16);
        captions.gotoTarget();
    }
}
nowKey.onLeftClick() { selectPage(0); }
libraryKey.onLeftClick() { selectPage(1); }
queueKey.onLeftClick() { selectPage(2); }
dspKey.onLeftClick() { selectPage(3); }
returnKey.onLeftClick() { selectPage(0); }
emptyKey.onLeftClick() { selectPage(1); }
visKey.onLeftClick() { choose(0); }
scopeKey.onLeftClick() { choose(1); }
artKey.onLeftClick() { choose(2); }
tracksKey.onLeftClick() {
    if (!inlinePanels || playing.getHeight() < 160) { selectPage(2); } else { choose(3); }
}
effectsKey.onLeftClick() {
    if (!inlinePanels || playing.getHeight() < 160) { selectPage(3); } else { choose(4); }
}
thumbKey.onLeftClick() { choose(2); }
// Don't let the host snap taps on text to the nearby DSP or info buttons.
song.onLeftButtonDown(int x, int y) { return 0; }
artist.onLeftButtonDown(int x, int y) { return 0; }
record.onLeftButtonDown(int x, int y) { return 0; }
scopeSwap.onLeftClick() { choose(2); }
formatKey.onLeftClick() { selectPage(3); }
timeKey.onLeftClick() {
    showRemaining(!timeLeft);
    System.setPrivateInt("signal", "remaining", timeLeft);
}
System.onVolumeChanged(int v) { knob(v); }
louder.onLeftClick() { setLevel(System.getVolume() + 5); }
softer.onLeftClick() { setLevel(System.getVolume() - 5); }
soundKey.onLeftButtonDown(int x, int y) {
    startY = y;
    initialVolume = System.getVolume();
    moved = 0;
    adjusting = 1;
}
Function int dragLevel(int y) {
    if (adjusting) {
        int travel = startY - y;
        if (travel > 3 || travel < -3) { moved = 1; }
        if (moved) { setLevel(initialVolume + travel * 2); }
    }
    return 0;
}
soundKey.onMouseMove(int x, int y) { dragLevel(y); }
// Some native drags deliver just the first and last coordinates.
soundKey.onLeftButtonUp(int x, int y) { dragLevel(y); adjusting = 0; }
soundKey.onLeftClick() { if (!moved) { showTools(!expanded); } }
optionsVolume.onLeftClick() { showTools(!expanded); }
closeKey.onLeftClick() { showTools(0); }
// gen_ff can reopen old standalone windows after loading a new skin.
startup.onTimer() {
    startup.stop();
    if (page != 1) { System.hideNamedWindow("{6B0EDF80-C9A5-11D3-9F26-00C04F39FFC6}"); }
    if (page != 2) { System.hideNamedWindow("{45F3F7C1-A6F3-4ee6-A15E-125E92FC3F8D}"); }
}
System.onScriptUnloading() { startup.stop(); delete startup; cadence.stop(); delete cadence; }
