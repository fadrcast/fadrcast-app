<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts" module>
	// Material Symbols « outlined », graisse 500. Seuls les dessins importés ici entrent dans le binaire.
	import accountCircleIcon from '@material-symbols/svg-500/outlined/account_circle.svg?raw';
	import addIcon from '@material-symbols/svg-500/outlined/add.svg?raw';
	import arrowBackIcon from '@material-symbols/svg-500/outlined/arrow_back.svg?raw';
	import arrowDownwardIcon from '@material-symbols/svg-500/outlined/arrow_downward.svg?raw';
	import arrowUpwardIcon from '@material-symbols/svg-500/outlined/arrow_upward.svg?raw';
	import brightnessAutoIcon from '@material-symbols/svg-500/outlined/brightness_auto.svg?raw';
	import calendarClockIcon from '@material-symbols/svg-500/outlined/calendar_clock.svg?raw';
	import calendarMonthIcon from '@material-symbols/svg-500/outlined/calendar_month.svg?raw';
	import cellTowerIcon from '@material-symbols/svg-500/outlined/cell_tower.svg?raw';
	import checkIcon from '@material-symbols/svg-500/outlined/check.svg?raw';
	import chevronLeftIcon from '@material-symbols/svg-500/outlined/chevron_left.svg?raw';
	import chevronRightIcon from '@material-symbols/svg-500/outlined/chevron_right.svg?raw';
	import closeIcon from '@material-symbols/svg-500/outlined/close.svg?raw';
	import contentCopyIcon from '@material-symbols/svg-500/outlined/content_copy.svg?raw';
	import darkModeIcon from '@material-symbols/svg-500/outlined/dark_mode.svg?raw';
	import deleteIcon from '@material-symbols/svg-500/outlined/delete.svg?raw';
	import downloadIcon from '@material-symbols/svg-500/outlined/download.svg?raw';
	import dragIndicatorIcon from '@material-symbols/svg-500/outlined/drag_indicator.svg?raw';
	import editIcon from '@material-symbols/svg-500/outlined/edit.svg?raw';
	import folderManagedIcon from '@material-symbols/svg-500/outlined/folder_managed.svg?raw';
	import groupAddIcon from '@material-symbols/svg-500/outlined/group_add.svg?raw';
	import imageIcon from '@material-symbols/svg-500/outlined/image.svg?raw';
	import keyIcon from '@material-symbols/svg-500/outlined/key.svg?raw';
	import keyboardArrowDownIcon from '@material-symbols/svg-500/outlined/keyboard_arrow_down.svg?raw';
	import keyboardArrowUpIcon from '@material-symbols/svg-500/outlined/keyboard_arrow_up.svg?raw';
	import libraryMusicIcon from '@material-symbols/svg-500/outlined/library_music.svg?raw';
	import lightModeIcon from '@material-symbols/svg-500/outlined/light_mode.svg?raw';
	import linkIcon from '@material-symbols/svg-500/outlined/link.svg?raw';
	import linkOffIcon from '@material-symbols/svg-500/outlined/link_off.svg?raw';
	import loginIcon from '@material-symbols/svg-500/outlined/login.svg?raw';
	import logoutIcon from '@material-symbols/svg-500/outlined/logout.svg?raw';
	import musicNoteIcon from '@material-symbols/svg-500/outlined/music_note.svg?raw';
	import myLocationIcon from '@material-symbols/svg-500/outlined/my_location.svg?raw';
	import openInNewIcon from '@material-symbols/svg-500/outlined/open_in_new.svg?raw';
	import pauseIcon from '@material-symbols/svg-500/outlined/pause-fill.svg?raw';
	import personAddIcon from '@material-symbols/svg-500/outlined/person_add.svg?raw';
	import personRemoveIcon from '@material-symbols/svg-500/outlined/person_remove.svg?raw';
	import playArrowIcon from '@material-symbols/svg-500/outlined/play_arrow-fill.svg?raw';
	import playlistAddIcon from '@material-symbols/svg-500/outlined/playlist_add.svg?raw';
	import refreshIcon from '@material-symbols/svg-500/outlined/refresh.svg?raw';
	import restartAltIcon from '@material-symbols/svg-500/outlined/restart_alt.svg?raw';
	import rssFeedIcon from '@material-symbols/svg-500/outlined/rss_feed.svg?raw';
	import saveIcon from '@material-symbols/svg-500/outlined/save.svg?raw';
	import searchIcon from '@material-symbols/svg-500/outlined/search.svg?raw';
	import sendIcon from '@material-symbols/svg-500/outlined/send.svg?raw';
	import skipNextIcon from '@material-symbols/svg-500/outlined/skip_next.svg?raw';
	import stopIcon from '@material-symbols/svg-500/outlined/stop-fill.svg?raw';
	import stopCircleIcon from '@material-symbols/svg-500/outlined/stop_circle.svg?raw';
	import firstPageIcon from '@material-symbols/svg-500/outlined/first_page.svg?raw';
	import lastPageIcon from '@material-symbols/svg-500/outlined/last_page.svg?raw';
	import fitWidthIcon from '@material-symbols/svg-500/outlined/fit_width.svg?raw';
	import swapHorizIcon from '@material-symbols/svg-500/outlined/swap_horiz.svg?raw';
	import syncIcon from '@material-symbols/svg-500/outlined/sync.svg?raw';
	import tuneIcon from '@material-symbols/svg-500/outlined/tune.svg?raw';
	import uploadIcon from '@material-symbols/svg-500/outlined/upload.svg?raw';
	import uploadFileIcon from '@material-symbols/svg-500/outlined/upload_file.svg?raw';
	import volumeUpIcon from '@material-symbols/svg-500/outlined/volume_up.svg?raw';
	import wandStarsIcon from '@material-symbols/svg-500/outlined/wand_stars.svg?raw';
	import warningIcon from '@material-symbols/svg-500/outlined/warning.svg?raw';
	import zoomInIcon from '@material-symbols/svg-500/outlined/zoom_in.svg?raw';
	import zoomOutIcon from '@material-symbols/svg-500/outlined/zoom_out.svg?raw';
	import barChartIcon from '@material-symbols/svg-500/outlined/bar_chart.svg?raw';
	import checkCircleIcon from '@material-symbols/svg-500/outlined/check_circle.svg?raw';
	import cloudOffIcon from '@material-symbols/svg-500/outlined/cloud_off.svg?raw';
	import dnsIcon from '@material-symbols/svg-500/outlined/dns.svg?raw';
	import errorIcon from '@material-symbols/svg-500/outlined/error.svg?raw';
	import groupsIcon from '@material-symbols/svg-500/outlined/groups.svg?raw';
	import historyIcon from '@material-symbols/svg-500/outlined/history.svg?raw';
	import moreHorizIcon from '@material-symbols/svg-500/outlined/more_horiz.svg?raw';
	import podcastsIcon from '@material-symbols/svg-500/outlined/podcasts.svg?raw';
	import queueMusicIcon from '@material-symbols/svg-500/outlined/queue_music.svg?raw';
	import scheduleIcon from '@material-symbols/svg-500/outlined/schedule.svg?raw';
	import settingsIcon from '@material-symbols/svg-500/outlined/settings.svg?raw';

	const ICONS = {
		bar_chart: barChartIcon,
		brightness_auto: brightnessAutoIcon,
		check_circle: checkCircleIcon,
		cloud_off: cloudOffIcon,
		dark_mode: darkModeIcon,
		dns: dnsIcon,
		error: errorIcon,
		groups: groupsIcon,
		history: historyIcon,
		light_mode: lightModeIcon,
		more_horiz: moreHorizIcon,
		podcasts: podcastsIcon,
		queue_music: queueMusicIcon,
		schedule: scheduleIcon,
		settings: settingsIcon,
		account_circle: accountCircleIcon,
		add: addIcon,
		arrow_back: arrowBackIcon,
		arrow_downward: arrowDownwardIcon,
		arrow_upward: arrowUpwardIcon,
		calendar_clock: calendarClockIcon,
		calendar_month: calendarMonthIcon,
		cell_tower: cellTowerIcon,
		check: checkIcon,
		chevron_left: chevronLeftIcon,
		chevron_right: chevronRightIcon,
		close: closeIcon,
		content_copy: contentCopyIcon,
		delete: deleteIcon,
		download: downloadIcon,
		drag_indicator: dragIndicatorIcon,
		edit: editIcon,
		folder_managed: folderManagedIcon,
		group_add: groupAddIcon,
		image: imageIcon,
		key: keyIcon,
		keyboard_arrow_down: keyboardArrowDownIcon,
		keyboard_arrow_up: keyboardArrowUpIcon,
		library_music: libraryMusicIcon,
		link: linkIcon,
		link_off: linkOffIcon,
		login: loginIcon,
		logout: logoutIcon,
		music_note: musicNoteIcon,
		my_location: myLocationIcon,
		open_in_new: openInNewIcon,
		pause: pauseIcon,
		person_add: personAddIcon,
		person_remove: personRemoveIcon,
		play_arrow: playArrowIcon,
		playlist_add: playlistAddIcon,
		refresh: refreshIcon,
		restart_alt: restartAltIcon,
		rss_feed: rssFeedIcon,
		save: saveIcon,
		search: searchIcon,
		send: sendIcon,
		skip_next: skipNextIcon,
		stop: stopIcon,
		stop_circle: stopCircleIcon,
		first_page: firstPageIcon,
		last_page: lastPageIcon,
		fit_width: fitWidthIcon,
		swap_horiz: swapHorizIcon,
		sync: syncIcon,
		tune: tuneIcon,
		upload: uploadIcon,
		upload_file: uploadFileIcon,
		volume_up: volumeUpIcon,
		wand_stars: wandStarsIcon,
		warning: warningIcon,
		zoom_in: zoomInIcon,
		zoom_out: zoomOutIcon
	};
	export type IconName = keyof typeof ICONS;

	/** Each file holds one path. */
	const path = (svg: string) => / d="([^"]+)"/.exec(svg)![1];
</script>

<script lang="ts">
	let { name }: { name: IconName } = $props();
</script>

<!-- Never alone to say something: a word or an `aria-label` goes with it. -->
<svg class="icon" data-icon={name} viewBox="0 -960 960 960" aria-hidden="true">
	<path d={path(ICONS[name])} />
</svg>
