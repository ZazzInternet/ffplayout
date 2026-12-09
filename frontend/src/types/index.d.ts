import type { JwtPayload } from 'jwt-decode'
import type { PlayoutConfig, Playlist as Ply } from './playout_config'

export {}

declare global {
    interface JwtPayloadExt extends JwtPayload {
        id: number
        channels: number[]
        role: string
        token_type: 'access' | 'refresh'
    }

    interface PlaylistExt extends Ply {
        startInSec: number
        lengthInSec: number
    }

    interface PlayoutConfigExt extends PlayoutConfig {
        playlist: PlaylistExt
    }

    interface PlayoutOutput {
        public_moq: boolean
        runtime_status?: string | null
        runtime_error?: string | null
        runtime_retryable?: boolean
        active?: boolean
        id: number
        name: string
        hls_variants: string
        stream_url: string
        stream_type: 'rtmp' | 'srt' | 'udp' | 'custom' | null
        stream_format: string | null
        hls_playlist_name: string | null
        hls_segment_duration: number | null
        hls_list_size: number | null
        desktop_fullscreen: boolean
        width: number
        height: number
        fps: number
        video_codec: string | null
        video_options: string
        protocol_options: string
        muxer_options: string
        metadata_options: string
        audio_codec: string | null
        audio_options: string
        audio_bitrate: number | null
        channel_id: number
    }

    interface CodecOption {
        name: string
        display_name: string
        codec_id: string
        hardware: boolean
        uses_bitrate: boolean
        settings: EncoderSetting[]
    }

    interface EncoderSetting {
        key: string
        label: string
        kind: 'select' | 'number'
        default: string
        choices: EncoderSettingChoice[]
        minimum: number | null
        maximum: number | null
        visible_when: EncoderSettingVisibility | null
    }

    interface EncoderSettingChoice {
        value: string
        label: string
    }

    interface EncoderSettingVisibility {
        key: string
        value: string
    }

    interface OutputCodecOptions {
        video: CodecOption[]
        audio: CodecOption[]
    }

    interface PlayoutCodecOptions {
        desktop_available: boolean
        moq: OutputCodecOptions
        hls: OutputCodecOptions
        hls_native?: OutputCodecOptions
        rtmp: OutputCodecOptions
        srt: OutputCodecOptions
        udp: OutputCodecOptions
        custom: OutputCodecOptions
        recording: OutputCodecOptions
    }

    interface TextPreset {
        id: number
        channel_id: number
        persistent: boolean
        name: string
        text: string
        use_filename: boolean
        font_family: string
        font_weight: 'normal' | 'semibold' | 'bold'
        filename_regex: string
        position_x: string
        position_y: string
        font_size: number
        line_spacing: number
        text_color: string
        text_opacity: number
        background_enabled: boolean
        background_color: string
        background_opacity: number
        background_padding: number
        opacity: number
        scroll_direction: 'none' | 'left_to_right' | 'right_to_left'
        scroll_speed: number
        scroll_repeat: number
        fade_in_seconds: number
        fade_out_seconds: number
    }

    interface Token {
        access: string
        refresh: string
    }

    interface DataAuth {
        uuid: string
    }

    interface Channel {
        id: number
        extra_extensions: string | string[]
        name: string
        preview_url: string
        public: string
        playlists: string
        storage: string
        timezone?: string
        active?: boolean
    }

    interface GlobalSettings {
        smtp_server: string
        smtp_user: string
        smtp_password_set: boolean
        smtp_starttls: boolean
        smtp_port: number
        notification_server: string
        notification_token_set: boolean
    }

    interface User {
        id: number
        username: string
        mail?: string
        password?: string
        confirm?: string
        admin?: boolean
        channel_ids?: number[]
        role_id?: number
        two_factor: boolean
    }

    interface Crumb {
        text: string
        path: string
    }

    interface Payload {
        method: string
        headers: any
        body?: any
    }

    interface Playlist {
        channel: string
        date: string
        program: PlaylistItem[]
    }

    /** A prepared playlist without its clips. */
    interface PlaylistSummary {
        id: number
        name: string
        /** Colour in the calendar, as `#rrggbb`. */
        color: string
        /** Starts over at its end; otherwise it plays once. */
        looped: boolean
        /** On air while nothing is scheduled. */
        is_default: boolean
        revision: number
        /** Number of clips. */
        count: number
        /** Seconds one pass through the playlist takes. */
        length: number
    }

    interface StoredPlaylist {
        id: number
        name: string
        color: string
        looped: boolean
        is_default: boolean
        revision: number
        program: PlaylistItem[]
    }

    /**
     * A calendar entry that puts a playlist on air. Times are wall-clock
     * times of the channel, written as `YYYY-MM-DDTHH:mm:ss`.
     */
    interface ScheduleEntry {
        id: number
        playlist_id: number
        start_at: string
        end_at: string
        /** Days the entry repeats on, 1 = Monday to 7 = Sunday. Empty: once. */
        weekdays: number[]
        /** Last day (`YYYY-MM-DD`) a repetition may start on. */
        repeat_until: string | null
        /** Cut the clip on air at start and end instead of waiting for it. */
        hard_cut: boolean
    }

    type ScheduleSource = 'schedule' | 'default' | 'filler'

    /** A span of the calendar with one source on air, in channel wall-clock times. */
    interface TimelineSegment {
        start: string
        end: string
        kind: ScheduleSource
        entry_id: number | null
        playlist_id: number | null
    }

    interface ScheduleTimeline {
        now: string
        timezone: string
        segments: TimelineSegment[]
    }

    /** Where the clip on air comes from. */
    interface OnAirSchedule {
        source: ScheduleSource
        entry_id: number | null
        playlist_id: number | null
        playlist_name: string | null
        /** Channel wall-clock time of the next change, if one is scheduled. */
        until: string | null
    }

    interface PlaylistItem {
        date?: string
        uid: string
        begin: number
        title?: string | null
        source: string
        audio?: string
        graphics?: unknown
        duration: number
        in: number
        out: number
        ad?: boolean
        overtime?: boolean
    }

    type WebStepAction = 'wait' | 'wait_for' | 'click' | 'type' | 'press' | 'goto' | 'script' | 'fullscreen'

    interface WebStep {
        action: WebStepAction
        selector: string
        value: string
        seconds: number
        optional: boolean
        secret: boolean
    }

    interface WebPage {
        id: number
        channel_id: number
        name: string
        url: string
        steps: WebStep[]
        audio: boolean
        zoom: number
        preroll: number
    }

    type AiProvider = '' | 'anthropic' | 'openai' | 'openrouter'

    /** AI services of the video generator; the keys stay on the server. */
    interface AiSettings {
        anthropic_key_set: boolean
        openai_key_set: boolean
        openrouter_key_set: boolean
        script_provider: AiProvider
        script_model: string
        voice_provider: AiProvider
        voice_model: string
        video_provider: AiProvider
        video_model: string
    }

    interface AiModel {
        id: string
        name: string
    }

    interface VideoScene {
        /** Clip below the storage of the channel. */
        image: string
        /** What the clip was filmed from. */
        prompt: string
        seconds: number
        motion: 'none' | 'zoom_in' | 'zoom_out' | 'pan_left' | 'pan_right'
        transition: 'cut' | 'fade' | 'slide' | 'wipe' | 'zoom'
        text: string
        text_position: 'top' | 'center' | 'bottom'
        text_size: 'small' | 'medium' | 'large'
        text_color: string
        text_boxed: boolean
    }

    interface VideoAudio {
        narration: string
        voice: string
        /** Spoken track below the storage; empty for none. */
        voice_file: string
        /** The narration text the spoken track was generated from. */
        spoken_narration: string
        /** How the AI voice speaks: language, accent, tone. */
        voice_style: string
        /** Recording below the storage whose voice the narration uses; empty for none. */
        voice_sample: string
        /** Voice, style and sample the spoken track was made with. */
        spoken_as: string
        /** Music below the storage; empty for none. */
        music: string
        music_volume: number
    }

    interface VideoRenderStatus {
        state: 'idle' | 'rendering' | 'done' | 'failed'
        /** `clips` while an AI service generates clips, `video` while rendering. */
        stage: string
        /** Finished share of the video from 0 to 1. */
        progress: number
        error: string
    }

    interface VideoProject {
        id: number
        channel_id: number
        name: string
        /** Length of the video in seconds. */
        seconds: number
        briefing: string
        /** Reference pictures, such as a logo, below the storage. */
        images: string[]
        scenes: VideoScene[]
        audio: VideoAudio
        /** Rendered file below the storage; empty before the first render. */
        output: string
        updated_at: string
        voice_seconds: number | null
        /** What the clips of the project have cost so far, in US dollars. */
        cost: number
        render: VideoRenderStatus
    }

    /** What the video generator offers with the current AI settings. */
    interface VideoOptions {
        script: boolean
        voice: boolean
        /** An AI service films video clips from a description. */
        video: boolean
        /** Clip lengths in seconds the video model offers; empty when unknown. */
        clip_seconds: number[]
        /** US dollars per second of video; null when the provider names none. */
        clip_price: number | null
        /** Most clips filmed in one go. */
        max_clips: number
        max_scenes: number
        /** What the clips of the channel have cost this month, in US dollars. */
        cost_month: number
        voices: string[]
        /** The speech model follows instructions on how to speak. */
        voice_style: boolean
        /** The speech model can speak with the voice of a recording. */
        voice_cloning: boolean
        /** Languages the provider documents for the speech model. */
        voice_languages: string[]
        /** Voice recordings of the channel. */
        samples: string[]
        music: string[]
    }

    interface WebPageTest {
        success: boolean
        error: string | null
        failed_step: number | null
        screenshot: string | null
    }

    interface FileObject {
        name: string
        duration: number
        /** Size in bytes. */
        size?: number
        /** Last modification as seconds since the Unix epoch. */
        modified?: number | null
    }

    interface Folder {
        uid: string
        name: string
    }

    interface FileFolderObject {
        source: string
        parent: string
        parent_folders: Folder[]
        folders: Folder[]
        files: FileObject[]
    }

    interface FolderObject {
        source: string
        parent: string
        folders: Folder[]
    }

    interface SourceObject {
        type: string
        src: string
    }

    interface TemplateItem {
        /** Identifies a block in the dialog; not sent. */
        uid?: string
        start: string
        duration: string
        shuffle: boolean
        paths: string[] | any[]
    }

    interface Template {
        sources: TemplateItem[]
    }

    interface BodyObject {
        paths?: string[]
        shuffle?: boolean
        template?: Template
        /** Seconds a generated playlist should last; without it every file plays once. */
        length?: number
    }

    interface SystemStatistics {
        cpu: { cores: number; usage: number }
        load: { one: number; five: number; fifteen: number }
        memory: { total: number; used: number; process: number }
        network?: { name: string; current_in: number; current_out: number; total_in: number; total_out: number }
        storage?: { path: string; total: number; free: number }
        swap: { total: number; used: number; free: number }
        system: { name?: string; kernel?: string; version?: string; ffp_version?: string }
    }

    interface LiveInputStatus {
        auto_takeover: boolean
        name?: string | null
        backend?: string | null
        id: number
        session: string
        ready: boolean
        selected: boolean
        valid_until?: string | null
    }

    /** The playlist slot that shows a live input right now. */
    interface IngestSlot {
        listener_id: number
        remaining: number
    }

    interface IngestLink {
        backend: string
        identifier: string
        options: Record<string, string>
    }

    interface IngestExtension {
        valid_until: string | null
        slot_remaining: number | null
    }

    interface ConfigUpdate {
        /** The running channel has to reload to use the saved settings. */
        requires_restart: boolean
        /** That reload closes the outputs instead of only reading the schedule again. */
        interrupts_output?: boolean
    }

    interface PlayoutStatus {
        running?: boolean
        /** The filler replaces the schedule while the outputs keep running. */
        paused?: boolean
        ingest_inputs?: LiveInputStatus[]
        ingest_slot?: IngestSlot | null
        media: PlaylistItem
        index: number
        audio?: AudioLevel
        loudness?: LiveLoudnessMetrics
        ingest: boolean
        ingest_listener_id?: number | null
        ingest_listener_name?: string | null
        ingest_listener_backend?: string | null
        mode: string
        elapsed: number
        shift: number
        title?: string
        /** Set while the channel plays its prepared playlists by calendar. */
        schedule?: OnAirSchedule | null
    }

    interface AudioLevel {
        rms_db: number
        peak_db: number
    }

    interface LiveLoudnessMetrics {
        momentary_lufs: number | null
        short_term_lufs: number | null
        integrated_lufs: number | null
        true_peak_dbtp: number | null
        rider_gain_db: number
        limiter_gain_reduction_db: number
    }

    interface SplitTime {
        id: number
        val: number
    }

    declare namespace Intl {
        type Key = 'calendar' | 'collation' | 'currency' | 'numberingSystem' | 'timeZone' | 'unit'

        function supportedValuesOf(input: Key): string[]
    }
}
