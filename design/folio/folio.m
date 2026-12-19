// SPDX-License-Identifier: GPL-3.0-or-later
// Folio. All targets are local to their parent, even after an interrupted slide.
Global Group root, mast, stage, jacket, disc, art, meters, deck, mini, nav, browser, queue, rack, preview;
Global GuiObject shade, visual, viewMark, tabMark, barL, barR, volumeFill;
Global Button playerTab, libraryTab, queueTab, dspTab, sleeveKey, visKey, meterKey, enlargeKey, recordKey;
Global Button foldKey, expandKey, backKey, emptyKey, levelKey, panKey, indexKey, formatKey, vuKey, timeKey;
Global Text song, artist, album, miniSong, miniArtist, technical, positionLabel, sectionName, volumeLabel, destination;
Global Slider seek;
Global Timer pulse, startup;
Global int height, surfaceW, surfaceH, wide, small, expanded, page, view, previousView;
Global int running, empty, zoom, countdown, dragging, ticks, leftLevel, rightLevel;
Global String lastTitle, lastInfo, lastPosition;

Function int place(GuiObject obj, int x, int y, int w, int h) {
    obj.cancelTarget();
    obj.setXmlParam("x", System.integerToString(x));
    obj.setXmlParam("y", System.integerToString(y));
    obj.setXmlParam("w", System.integerToString(w));
    obj.setXmlParam("h", System.integerToString(h));
    return 0;
}

Function int glide(GuiObject obj, int x, int y, int w, int h, int moveIt) {
    if (!moveIt) { return place(obj,x,y,w,h); }
    obj.cancelTarget();
    obj.setTargetX(x);
    obj.setTargetY(y);
    obj.setTargetW(w);
    obj.setTargetH(h);
    obj.setTargetSpeed(0.31);
    obj.gotoTarget();
    return 0;
}

Function int slide(GuiObject obj, int x, int moveIt) {
    obj.cancelTarget();
    if (moveIt) {
        obj.setTargetX(x);
        obj.setTargetSpeed(0.20);
        obj.gotoTarget();
    } else { obj.setXmlParam("x", System.integerToString(x)); }
    return 0;
}

// A pause leaves the disc partly exposed so it remains a play target.
// A zoomed sleeve hides the vinyl. No timer or bitmap rotation runs at rest.
Function int press(int motion) {
    int side = (surfaceW - 44) * 73 / 100;
    if (side > surfaceH - 32) { side = surfaceH - 32; }
    if (side > 512) { side = 512; }
    int reveal = side * 37 / 100;
    if (!running) { reveal = side * 18 / 100; }
    if (reveal < 48) { reveal = 48; }
    if (zoom) {
        side = surfaceW - 44;
        if (side > surfaceH - 24) { side = surfaceH - 24; }
        if (side > 640) { side = 640; }
        reveal = 0;
    }
    int rim = side / 50;
    int x = (surfaceW - side - reveal + rim) / 2;
    if (zoom) { x = (surfaceW-side) / 2; }
    int y = (surfaceH - side) / 2;
    int pad = side / 20;
    glide(disc,x+reveal+rim,y+rim,side-2*rim,side-2*rim,motion);
    glide(shade,x-pad,y-pad,side+2*pad,side+2*pad+4,motion);
    glide(jacket,x,y,side,side,motion);
    return 0;
}

Function int point(GuiObject bar, int amplitude, int last) {
    int value = 0;
    if (amplitude > 0) {
        value = 22 + 10 * System.log10(amplitude / 255.0);
        if (value < 1) { value = 1; }
        if (value > 22) { value = 22; }
    }
    if (last > value + 2) { value = last - 2; }
    if (last != value) {
        if (value == 0) { bar.hide(); }
        else {
            bar.setXmlParam("w", System.integerToString(value * 5));
            bar.show();
        }
    }
    return value;
}

Function int cadence() {
    if (running && (page == 0 || !expanded || wide)) { pulse.start(); }
    else {
        pulse.stop();
        barL.hide();
        barR.hide();
        leftLevel = 0;
        rightLevel = 0;
    }
    return 0;
}

Function int arrange() {
    int detailH = surfaceH;
    int full = page > 0 && expanded && !wide;
    if (full) {
        detailH = height - 198;
        deck.hide();
        mini.show();
    } else {
        mini.hide();
        deck.show();
    }
    if (page == 0) {
        root.findObject("views").show();
        root.findObject("section").hide();
        stage.show();
    } else {
        stage.hide();
        root.findObject("views").hide();
        root.findObject("section").show();
    }
    expandKey.hide();
    foldKey.hide();
    if (!wide) {
        if (expanded) { foldKey.show(); } else { expandKey.show(); }
    }
    place(queue,0,60,surfaceW,detailH);
    place(browser,0,60,surfaceW,detailH);
    place(rack,0,60,surfaceW,detailH);
    place(root.findObject("library.actions"),(surfaceW-300)/2,(detailH-150)/2,300,150);
    root.findObject("queue.tools").setXmlParam("x",System.integerToString((surfaceW-380)/2));
    root.findObject("bank").setXmlParam("x",System.integerToString((surfaceW-360)/2));
    cadence();
    return 0;
}

Function int fit(int w, int h) {
    height = h;
    wide = w >= 772;
    small = h < 654 && !wide;
    int panelX = (w-432)/2;
    int panelH = 344;
    int panelY = h-408;
    surfaceW = w;
    surfaceH = h-468;
    if (small) {
        panelH = 300;
        panelY = h-364;
        surfaceH = h-424;
        root.findObject("edition").hide();
        root.findObject("body").setXmlParam("y","0");
    } else {
        root.findObject("edition").show();
        root.findObject("body").setXmlParam("y","44");
    }
    if (wide) {
        surfaceW = w-432;
        surfaceH = h-60;
        panelX = surfaceW;
        panelY = (h-408)/2;
        root.findObject("seam").setXmlParam("x",System.integerToString(panelX));
        root.findObject("seam").show();
    } else { root.findObject("seam").hide(); }
    place(mast,0,0,surfaceW,60);
    place(root.findObject("views"),(surfaceW-216)/2,0,216,60);
    place(stage,0,60,surfaceW,surfaceH);
    place(deck,panelX,panelY,432,panelH);
    place(mini,0,h-138,w,74);
    place(nav,panelX,h-64,432,64);
    preview.hide();
    dragging = 0;
    press(0);
    arrange();
    return 0;
}

Function int choose(int which, int animate) {
    if (which != 1) { previousView = which; }
    view = which;
    sleeveKey.setActivated(view == 0);
    visKey.setActivated(view == 1);
    meterKey.setActivated(view == 2);
    if (view == 0) { art.show(); } else { art.hide(); }
    if (view == 1) { visual.show(); } else { visual.hide(); }
    if (view == 2) { meters.show(); } else { meters.hide(); }
    slide(viewMark,16+72*view,animate);
    System.setPrivateInt("folio","view",view);
    return 0;
}

Function int fadeIn(GuiObject obj) {
    obj.cancelTarget();
    obj.setAlpha(96);
    obj.setTargetA(255);
    obj.setTargetSpeed(0.18);
    obj.gotoTarget();
    return 0;
}

Function int selectPage(int n, int animate) {
    if (page == n && animate) { return 0; }
    page = n;
    dragging = 0;
    preview.hide();
    browser.hide();
    queue.hide();
    rack.hide();
    if (n == 1) { sectionName.setText("Library"); browser.show(); }
    if (n == 2) { sectionName.setText("Queue"); queue.show(); }
    if (n == 3) { sectionName.setText("DSP"); rack.show(); }
    playerTab.setActivated(n == 0);
    libraryTab.setActivated(n == 1);
    queueTab.setActivated(n == 2);
    dspTab.setActivated(n == 3);
    slide(tabMark,22+100*n,animate);
    arrange();
    if (animate && !wide && expanded) {
        if (n == 0) { fadeIn(deck); }
        else { fadeIn(mini); }
    }
    System.setPrivateInt("folio","page",page);
    return 0;
}

Function int heightMode(int full) {
    expanded = full;
    System.setPrivateInt("folio","expanded",expanded);
    arrange();
    if (full) { fadeIn(mini); } else { fadeIn(deck); }
    return 0;
}

Function int playback(int on) {
    int change = running != on;
    running = on;
    if (on) {
        root.findObject("play").hide();
        root.findObject("pause").show();
        root.findObject("mini.play").hide();
        root.findObject("mini.pause").show();
    } else {
        root.findObject("pause").hide();
        root.findObject("play").show();
        root.findObject("mini.pause").hide();
        root.findObject("mini.play").show();
    }
    if (change) { press(page == 0 && view == 0 && !zoom); }
    cadence();
    return 0;
}

Function int volume(int v) {
    volumeLabel.setText(System.integerToString((100*v + 127) / 255) + "%");
    if (v == 0) { volumeFill.hide(); }
    else {
        volumeFill.setXmlParam("w", System.integerToString((167*v + 127) / 255));
        volumeFill.show();
    }
    return 0;
}

Function int clockMode(int remaining) {
    countdown = remaining;
    if (remaining) {
        root.findObject("elapsed").hide();
        root.findObject("remaining").show();
    } else {
        root.findObject("remaining").hide();
        root.findObject("elapsed").show();
    }
    return 0;
}

Function int infoLine() {
    String value = System.strupper(System.getDecoderName(System.getPlayItemString()));
    if (System.strsearch(value, "NULLSOFT ") == 0) {
        value = System.strupper(System.getExtension(System.getPlayItemString()));
    }
    if (value == "UNKNOWN" || value == "NONE") { value = ""; }
    int bits = System.stringToInteger(System.getPlayItemMetadataString("bitrate")) / 1000;
    int hz = System.stringToInteger(System.getPlayItemMetadataString("alpaca.sample_rate_hz"));
    int coarse = System.stringToInteger(System.getPlayItemMetadataString("srate")) / 1000;
    if (bits > 0) { value = value + "   " + System.integerToString(bits) + " kbps"; }
    if (hz > 0) {
        if (hz % 1000 == 0) { value = value + "   " + System.integerToString(hz/1000) + " kHz"; }
        else {
            if (hz % 100 == 0) { value = value + "   " + System.floatToString(hz/1000.0,1) + " kHz"; }
            else { value = value + "   " + System.integerToString(hz) + " Hz"; }
        }
    } else {
        if (coarse > 0) { value = value + "   ~" + System.integerToString(coarse) + " kHz"; }
    }
    if (value == "") { value = System.getSongInfoText(); }
    if (value == "") { value = "Now playing"; }
    if (empty) { value = "Alpaca"; }
    if (value != lastInfo) {
        lastInfo = value;
        technical.setText(value);
    }
    int count = System.getPlaylistLength();
    int index = System.getPlaylistIndex()+1;
    String number = "Queue";
    if (count > 0 && index > 0 && index <= count) {
        number = System.integerToString(index) + "  /  " + System.integerToString(count);
    }
    if (lastPosition != number) {
        lastPosition = number;
        positionLabel.setText(number);
    }
    return 0;
}

Function int refresh() {
    String title = System.getPlayItemMetadataString("title");
    String by = System.getPlayItemMetadataString("artist");
    String release = System.getPlayItemMetadataString("album");
    if (title == "") { title = System.getPlayItemDisplayTitle(); }
    empty = title == "" || (title == "Alpaca" && System.getPlaylistLength() == 0);
    if (empty) {
        title = "Choose music";
        by = "Browse the library";
        release = "";
        root.findObject("details").hide();
        emptyKey.show();
    } else {
        emptyKey.hide();
        root.findObject("details").show();
    }
    song.setText(title);
    artist.setText(by);
    album.setText(release);
    miniSong.setText(title);
    miniArtist.setText(by);
    if (lastTitle != "" && lastTitle != title) { fadeIn(root.findObject("type")); }
    lastTitle = title;
    infoLine();
    return 0;
}

Function int scrub(int pos) {
    int total = System.getPlayItemLength();
    if (total <= 0) { return 0; }
    int x = 22 + 388*pos/10000 - 50;
    if (x < 16) { x = 16; }
    if (x > 316) { x = 316; }
    preview.setXmlParam("x",System.integerToString(x));
    int time = total * (pos / 10000.0);
    destination.setText(System.integerToTime(time));
    preview.show();
    return 0;
}

System.onScriptLoaded() {
    root = System.getScriptGroup();
    mast = root.findObject("header");
    stage = root.findObject("stage");
    disc = root.findObject("vinyl");
    shade = root.findObject("shade");
    jacket = root.findObject("sleeve");
    art = root.findObject("art");
    visual = root.findObject("visualizer");
    meters = root.findObject("meters");
    deck = root.findObject("deck");
    mini = root.findObject("mini");
    nav = root.findObject("navigation");
    browser = root.findObject("alpaca.library.inline");
    queue = root.findObject("queue");
    rack = root.findObject("effects");
    sectionName = root.findObject("section.name");
    playerTab = root.findObject("tab.player");
    libraryTab = root.findObject("tab.library");
    queueTab = root.findObject("tab.queue");
    dspTab = root.findObject("tab.dsp");
    backKey = root.findObject("mini.back");
    expandKey = root.findObject("expand");
    foldKey = root.findObject("collapse");
    viewMark = root.findObject("view.mark");
    tabMark = root.findObject("mark");
    sleeveKey = root.findObject("source.art");
    visKey = root.findObject("source.vis");
    meterKey = root.findObject("source.scope");
    recordKey = root.findObject("disc.tap");
    enlargeKey = root.findObject("enlarge");
    emptyKey = root.findObject("empty");
    levelKey = root.findObject("level.swap");
    panKey = root.findObject("balance.swap");
    indexKey = root.findObject("index.queue");
    formatKey = root.findObject("format.dsp");
    vuKey = root.findObject("vu.meters");
    timeKey = root.findObject("time.swap");
    barL = root.findObject("bar.l");
    barR = root.findObject("bar.r");
    technical = root.findObject("format");
    positionLabel = root.findObject("ordinal");
    volumeFill = root.findObject("volume.fill");
    volumeLabel = root.findObject("volume.value");
    song = root.findObject("title");
    artist = root.findObject("artist");
    album = root.findObject("release");
    miniSong = root.findObject("mini.title");
    miniArtist = root.findObject("mini.artist");
    seek = root.findObject("seek");
    preview = root.findObject("preview");
    destination = root.findObject("destination");
    pulse = new Timer;
    pulse.setDelay(50);
    startup = new Timer;
    startup.setDelay(300);
    startup.start();
    running = System.getStatus() == 1;
    expanded = System.getPrivateInt("folio","expanded",1);
    zoom = System.getPrivateInt("folio","zoom",0);
    int display = System.getPrivateInt("folio","view",0);
    int saved = System.getPrivateInt("folio","page",0);
    if (display < 0 || display > 2) { display = 0; }
    if (saved < 0 || saved > 3) { saved = 0; }
    fit(root.getWidth(),root.getHeight());
    choose(display,0);
    selectPage(saved,0);
    clockMode(System.getPrivateInt("folio","remaining",0));
    playback(running);
    volume(System.getVolume());
    refresh();
}

root.onResize(int x, int y, int w, int h) { fit(w,h); }
System.onPlay() { playback(1); refresh(); }
System.onResume() { playback(1); refresh(); }
System.onStop() { playback(0); infoLine(); }
System.onPause() { playback(0); infoLine(); }
System.onTitleChange(String name) { refresh(); }
System.onInfoChange(String info) { refresh(); }
System.onVolumeChanged(int v) { volume(v); }

pulse.onTimer() {
    if (!small) {
        leftLevel = point(barL,System.getLeftVuMeter(),leftLevel);
        rightLevel = point(barR,System.getRightVuMeter(),rightLevel);
    }
    ticks = ticks+1;
    if (ticks >= 20) { ticks = 0; infoLine(); }
}
startup.onTimer() {
    startup.stop();
    if (page != 1) { System.hideNamedWindow("{6B0EDF80-C9A5-11D3-9F26-00C04F39FFC6}"); }
    if (page != 2) { System.hideNamedWindow("{45F3F7C1-A6F3-4ee6-A15E-125E92FC3F8D}"); }
}
System.onKeyDown(String key) {
    if (key == "alpaca.metadata.changed") { refresh(); }
    if (key == "alpaca.vis.show") { selectPage(0,1); choose(1,1); }
    if (key == "alpaca.vis.hide" && view == 1) { choose(previousView,1); }
    if (key == "alpaca.scope.ready") {
        startup.stop();
        root.findObject("fallback.scope").hide();
        root.findObject("bank").hide();
        root.findObject("native.ml").hide();
        root.findObject("playlist").hide();
        root.findObject("queue.tools").hide();
        root.findObject("play.file").hide();
        root.findObject("append.files").hide();
    }
}
playerTab.onLeftClick() { selectPage(0,1); }
libraryTab.onLeftClick() { selectPage(1,1); }
queueTab.onLeftClick() { selectPage(2,1); }
dspTab.onLeftClick() { selectPage(3,1); }
foldKey.onLeftClick() { heightMode(0); }
expandKey.onLeftClick() { heightMode(1); }
backKey.onLeftClick() { selectPage(0,1); }
emptyKey.onLeftClick() { selectPage(1,1); }
sleeveKey.onLeftClick() { choose(0,1); }
visKey.onLeftClick() { choose(1,1); }
meterKey.onLeftClick() { choose(2,1); }
enlargeKey.onLeftClick() {
    if (empty) { selectPage(1,1); }
    else {
        zoom = !zoom;
        System.setPrivateInt("folio","zoom",zoom);
        press(1);
    }
}
recordKey.onLeftClick() {
    if (empty) { selectPage(1,1); }
    else {
        if (running) { System.pause(); } else { System.play(); }
    }
}
indexKey.onLeftClick() { selectPage(2,1); }
formatKey.onLeftClick() { selectPage(3,1); }
vuKey.onLeftClick() { selectPage(0,1); choose(2,1); }
levelKey.onLeftClick() { root.findObject("level").hide(); root.findObject("balance").show(); }
panKey.onLeftClick() { root.findObject("balance").hide(); root.findObject("level").show(); }
timeKey.onLeftClick() {
    clockMode(!countdown);
    System.setPrivateInt("folio","remaining",countdown);
}
song.onLeftButtonDown(int x, int y) { return 0; }
artist.onLeftButtonDown(int x, int y) { return 0; }
album.onLeftButtonDown(int x, int y) { return 0; }
seek.onLeftButtonDown(int x, int y) { dragging = 1; scrub(seek.getPosition()); }
seek.onSetPosition(int pos) { if (dragging) { scrub(pos); } }
seek.onLeftButtonUp(int x, int y) { dragging = 0; preview.hide(); }
System.onScriptUnloading() { pulse.stop(); delete pulse; startup.stop(); delete startup; }
