import {invoke} from "@tauri-apps/api/core"
import {logger} from "$lib/model/DebugLog.svelte"
import {tauriObject} from "$lib/tauri/TauriObject"

/**
 * 画面キャプチャ保護（Android の FLAG_SECURE 相当）のフロント側ラッパ。
 *
 * 通常はキャプチャ ON（保護 OFF）で動作し、認証必須サーバーに接続している間だけ
 * 保護を有効化して、タスク切り替え時のサムネイル・スクショ・録画から内容を隠す。
 *
 * Rust コマンド `set_content_protection` が全プラットフォームを吸収する:
 * - Windows / macOS : Tauri 標準の content protection
 * - Android          : FLAG_SECURE
 * - iOS              : secureTextEntry レイヤーによるキャプチャ除外
 * - Linux / 非 Tauri : no-op
 */
class ScreenGuard {
  private current: boolean | undefined = undefined

  /**
   * @param secure true でキャプチャ禁止（内容を隠す）, false で通常表示。
   */
  async setSecure(secure: boolean): Promise<void> {
    if (!tauriObject.isAvailable) return
    if (this.current === secure) return
    this.current = secure
    try {
      await invoke("set_content_protection", {enabled: secure})
      logger.info(`screen guard: content protection ${secure ? "ON" : "OFF"}`)
    } catch (e) {
      this.current = undefined
      logger.error(`set_content_protection failed: ${e}`)
    }
  }
}

export const screenGuard = new ScreenGuard()
