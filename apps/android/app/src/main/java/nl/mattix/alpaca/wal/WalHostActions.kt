// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import nl.mattix.alpaca.R
import nl.mattix.alpaca.state.AmpMenu
import nl.mattix.alpaca.state.AmpMenuItem
import nl.mattix.alpaca.state.MenuAnchor
import nl.mattix.alpaca.state.WinampViewModel
import nl.mattix.alpaca.state.WindowStore
import nl.mattix.alpaca.ui.menu.MenuBarSection
import nl.mattix.alpaca.ui.menu.playlistRowMenu
import nl.mattix.alpaca.ui.menu.visualizationItems
import nl.mattix.alpaca.ui.menu.visualizationMenu
import nl.mattix.alpaca.ui.window.PlaylistMenuActions
import nl.mattix.alpaca.ui.window.playlistMenus
import nl.mattix.walkit.ActionFrom

/**
 * What the player does for a modern skin's buttons that reach outside the skin: each host action
 * and file request goes to one of these, on the main thread. A menu the skin asks for pops where
 * the finger last went down on the skin ([pressAt]).
 */
@Suppress("LongParameterList") // one for each thing outside the skin its buttons reach
internal class WalHostActions(
    /**
     * The main menu: the skin's menu, system menu and control menu buttons; a menu bar entry opens
     * the part it names, when the main menu has it.
     */
    private val openMenu: (MenuBarSection?, MenuAnchor?) -> Unit,
    private val minimize: () -> Unit,
    /** The main window's close button: stops the music and closes the player, as the classic X does. */
    private val exit: () -> Unit,
    private val toggleLibrary: () -> Unit,
    /** The visualizer window, which shows Milkdrop or AVS as picked. */
    private val toggleVisualizer: () -> Unit,
    /** Opens the visualizer window, as Winamp Modern's Detach Visualizer and Detach Video move it out of the drawer. */
    private val showVisualizer: () -> Unit,
    private val visualizationMenu: (MenuAnchor?) -> Unit,
    /** The equalizer's presets menu, as its PRESETS button opens it. */
    private val eqPresets: (MenuAnchor?) -> Unit = {},
    private val fullscreenVisualizer: () -> Unit,
    private val nextPreset: () -> Unit,
    private val previousPreset: () -> Unit,
    /** The file picker; true to play what is picked, for Play on an empty playlist. */
    private val pickFile: (andPlay: Boolean) -> Unit,
    /** View file info for the song playing, as the classic clutter bar's I opens it. */
    private val fileInfo: () -> Unit,
    /** Open in a modern skin replaces the queue and plays the chosen file or directory. */
    private val openPickerMenu: ((MenuAnchor?) -> Unit)? = null,
    /** The about box, as a classic skin's Winamp logo opens it. */
    private val about: () -> Unit = {},
    /** Always On Top on or off, as the classic clutter bar's A switches it. */
    private val alwaysOnTop: () -> Unit = {},
    /** The clutter bar's D: the classic skin fills the screen, or its windows go apart again. */
    private val doubleSize: () -> Unit = {},
    /** A pick from a classic playlist's bottom-button menus, with where the finger went down. */
    private val playlistPick: (pick: String, anchor: MenuAnchor?) -> Unit = { _, _ -> },
    /** The classic playlist's selected row, or null for none. */
    private val selectRow: (Int?) -> Unit = {},
    /** The classic playlist's selected rows, from a press with Ctrl or Shift held. */
    private val selectRows: (List<Int>) -> Unit = {},
    /** The item menu of a classic playlist's row, from a long press on it, with where the finger held. */
    private val rowMenu: (row: Int, anchor: MenuAnchor?) -> Unit = { _, _ -> },
) : WalSink {
    /**
     * Where the last press on the skin went down: it makes the menu anchor there when a menu
     * opens, measured from the main window's rect of that moment. Null before the first press.
     */
    var pressAt: (() -> MenuAnchor)? = null

    /**
     * The menu anchor over a rect of the skin a host action came from ([ActionFrom]): a menu the
     * action opens goes against the button that sent it. Null before the skin is placed.
     */
    var anchorFor: ((ActionFrom) -> MenuAnchor)? = null

    override fun hostAction(
        action: String,
        param: String?,
        from: ActionFrom?,
    ) {
        val at = anchorOf(from)
        when (val a = HostAction.of(action, param)) {
            HostAction.Close -> {
                exit()
            }

            HostAction.Minimize -> {
                minimize()
            }

            is HostAction.Menu, HostAction.VisualizationMenu, HostAction.EqPresets -> {
                buttonMenu(a, at)
            }

            // the video's too: Alpaca plays no video, and the skin's video area shows the visualizer
            HostAction.Fullscreen -> {
                fullscreenVisualizer()
            }

            HostAction.NextPreset, HostAction.PreviousPreset -> {
                if (a == HostAction.NextPreset) nextPreset() else previousPreset()
            }

            HostAction.TrackInfo -> {
                fileInfo()
            }

            HostAction.About -> {
                about()
            }

            HostAction.AlwaysOnTop, HostAction.DoubleSize -> {
                clutterBar(a)
            }

            is HostAction.Playlist, is HostAction.PlaylistSelect, is HostAction.PlaylistSelection, is HostAction.PlaylistMenu -> {
                playlist(a, at)
            }

            // the video too: Alpaca plays no video, and the skin's video area shows the visualizer
            is HostAction.Show -> {
                if (a.window == "avs" || a.window == "video") showVisualizer()
            }

            // the windows the app shows; video and any other window are not there to show
            is HostAction.Toggle -> {
                when (a.window) {
                    "ml" -> toggleLibrary()
                    "avs" -> toggleVisualizer()
                    else -> Unit
                }
            }

            null -> {
                Unit
            }
        }
    }

    /** Where a menu goes: against what sent the action ([from]), else where the finger last went down. */
    private fun anchorOf(from: ActionFrom?): MenuAnchor? = from?.let { anchorFor?.invoke(it) } ?: pressAt?.invoke()

    /**
     * The menu a skin's button opens, at [at]: the main menu or a part of it, the visualization
     * menu or the equalizer's presets.
     */
    private fun buttonMenu(
        a: HostAction,
        at: MenuAnchor?,
    ) {
        when (a) {
            is HostAction.Menu -> openMenu(MenuBarSection.of(a.section), at)
            HostAction.EqPresets -> eqPresets(at)
            else -> visualizationMenu(at)
        }
    }

    /** A classic clutter bar's A (Always On Top) or D (here: fill the screen). */
    private fun clutterBar(a: HostAction) {
        if (a == HostAction.DoubleSize) doubleSize() else alwaysOnTop()
    }

    /** A classic playlist's pick, a submenu of it at [at], the row it selected, or a row's menu at [at]. */
    private fun playlist(
        a: HostAction,
        at: MenuAnchor?,
    ) {
        when (a) {
            is HostAction.Playlist -> playlistPick(a.pick, at)
            is HostAction.PlaylistSelect -> selectRow(a.row)
            is HostAction.PlaylistSelection -> selectRows(a.rows)
            is HostAction.PlaylistMenu -> rowMenu(a.row, at)
            else -> Unit
        }
    }

    override fun openFile(andPlay: Boolean) {
        if (andPlay || openPickerMenu == null) pickFile(andPlay) else openPickerMenu(pressAt?.invoke())
    }

    companion object {
        /**
         * The actions for [vm]'s player: the library and the visualizer window open and close as the
         * main menu opens them, the visualization menu grays the in-player modes a modern skin does
         * not show, fullscreen and the preset buttons reach the visualizer only while its window or
         * the skin shows it ([WinampState.visInSkin]), file info shows the song playing, or the
         * last one that played, and a classic playlist's picks do what the same entries of the
         * app's own playlist menus do ([playlistMenus], with [playlist]'s pickers), on the row the
         * skin selected.
         */
        @Suppress("LongParameterList") // one for each thing outside the skin its buttons reach
        fun of(
            vm: WinampViewModel,
            openMenu: (MenuBarSection?, MenuAnchor?) -> Unit,
            onMinimize: () -> Unit,
            openFile: (andPlay: Boolean) -> Unit,
            onExit: () -> Unit = {},
            onAlwaysOnTop: () -> Unit = {},
            playlist: () -> PlaylistMenuActions = { PlaylistMenuActions() },
        ): WalHostActions {
            val s = vm.state
            return WalHostActions(
                openMenu = openMenu,
                minimize = onMinimize,
                exit = onExit,
                toggleLibrary = {
                    s.setWindowOpen(WindowStore.LIBRARY, !s.libraryOpen) { on ->
                        if (on) vm.libraryOps.open() else s.libraryOpen = false
                    }
                },
                toggleVisualizer = { s.setWindowOpen(WindowStore.MILKDROP, !s.milkdropOn) { vm.presetOps.setWindowOpen(it) } },
                showVisualizer = { s.setWindowOpen(WindowStore.MILKDROP, true) { vm.presetOps.setWindowOpen(it) } },
                visualizationMenu = { anchor ->
                    s.activeMenu =
                        visualizationMenu(vm, anchor).copy(
                            items =
                                visualizationItems(
                                    vm,
                                    modernPlayer =
                                        vm.skinOps.wal?.classic != true,
                                ),
                        )
                },
                // fullscreen shows only while the window or the skin shows the visualizer
                eqPresets = { anchor -> s.activeMenu = vm.eqOps.presetsMenu(anchor) },
                fullscreenVisualizer = {
                    if (!s.visInSkin) s.setWindowOpen(WindowStore.MILKDROP, true) { vm.presetOps.setWindowOpen(it) }
                    s.milkdropFullscreen = true
                },
                nextPreset = { if (s.milkdropOn || s.visInSkin) s.visualCommands?.nextPreset() },
                previousPreset = { if (s.milkdropOn || s.visInSkin) s.visualCommands?.previousPreset() },
                pickFile = openFile,
                openPickerMenu =
                    if (vm.skinOps.wal?.classic == true) {
                        null
                    } else {
                        { at ->
                            s.activeMenu =
                                AmpMenu(
                                    vm.words.get(R.string.menu_open),
                                    listOf(
                                        AmpMenuItem.Action(vm.words.get(R.string.menu_play_file)) { playlist().playFile() },
                                        AmpMenuItem.Action(vm.words.get(R.string.menu_play_directory)) { playlist().playDir() },
                                    ),
                                    at,
                                )
                        }
                    },
                fileInfo = {
                    val inline =
                        vm.skinOps.wal
                            ?.layout
                            ?.fileInfoRect != null
                    vm.trackInfoOps.show(if (inline) s.currentTrack ?: s.lastPlayed else s.lastPlayed)
                },
                about = { s.aboutOpen = true },
                alwaysOnTop = onAlwaysOnTop,
                doubleSize = { WalFilled.toggle(vm.getApplication()) },
                playlistPick = { pick, anchor ->
                    val id = PLAYLIST_ENTRIES[pick]
                    val entry = playlistMenus(playlist()).flatMap { it.entries }.firstOrNull { it.id == id }
                    entry?.action?.invoke(vm)
                    // a submenu (Sort list) opens where the finger went down on the skin
                    if (anchor != null && pick == "sort") s.activeMenu = s.activeMenu?.copy(anchor = anchor)
                },
                selectRow = { row -> if (row == null) vm.playlistOps.selectZero() else vm.playlistOps.selectTrack(row) },
                selectRows = { rows -> s.selectedRows = rows.filter { it in s.playlist.indices }.toSet() },
                rowMenu = { row, anchor ->
                    if (row in s.playlist.indices) {
                        s.activeMenu = playlistRowMenu(vm, row, anchor ?: MenuAnchor(WindowStore.PLAYLIST, 0, 0, 0, 0))
                    }
                },
            )
        }

        /** The entry of the app's own playlist menus ([playlistMenus]) each of walkit's classic playlist picks stands for. */
        val PLAYLIST_ENTRIES =
            mapOf(
                "add_url" to "pl.menu.add.url",
                "add_dir" to "pl.menu.add.dir",
                "add_file" to "pl.menu.add.file",
                "remove_misc" to "pl.menu.rem.misc",
                "remove_all" to "pl.menu.rem.all",
                "crop" to "pl.menu.rem.crop",
                "remove_selected" to "pl.menu.rem.selected",
                "select_invert" to "pl.menu.sel.invert",
                "select_none" to "pl.menu.sel.zero",
                "select_all" to "pl.menu.sel.all",
                "sort" to "pl.menu.misc.sort",
                "file_info" to "pl.menu.misc.info",
                "misc_options" to "pl.menu.misc.opts",
                "list_new" to "pl.menu.list.new",
                "list_save" to "pl.menu.list.save",
                "list_load" to "pl.menu.list.load",
            )
    }
}
