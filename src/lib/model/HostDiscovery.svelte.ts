import {tauriMdns, type IDiscoveredService} from "$lib/tauri/TauriMdns"
import {logger} from "$lib/model/DebugLog.svelte"

class HostDiscovery {
  services = $state<IDiscoveredService[]>([])
  isScanning = $state(false)

  async start(): Promise<void> {
    if (this.isScanning) return
    this.services = []
    this.isScanning = true
    await tauriMdns.start(
      (s) => this.upsert(s),
      (name) => this.remove(name),
    )
    logger.info(`mdns scan started`)
  }

  /**
   * mDNS デーモンを作り直して即座に再問い合わせする。
   * mdns-sd の browse は再問い合わせ間隔が 1,2,4,8...秒と倍々に伸びる（最大1時間）ため、
   * 起動直後に macOS の「ローカルネットワーク」許可ダイアログで送信が遮断されていた場合など、
   * 許可後もしばらく何も見つからない。ユーザーが一覧を見るタイミングで呼び出して取りこぼしを防ぐ。
   * 既に見つかっているサービスは保持する（ちらつき防止）。
   */
  private rescanning = false
  async rescan(): Promise<void> {
    if (this.rescanning) return
    this.rescanning = true
    try {
      if (this.isScanning) {
        await tauriMdns.stop()
      }
      this.isScanning = true
      await tauriMdns.start(
        (s) => this.upsert(s),
        (name) => this.remove(name),
      )
      logger.info(`mdns rescan started`)
    } finally {
      this.rescanning = false
    }
  }

  async stop(): Promise<void> {
    if (!this.isScanning) return
    await tauriMdns.stop()
    this.isScanning = false
    logger.info(`mdns scan stopped`)
  }

  private upsert(s: IDiscoveredService): void {
    const idx = this.services.findIndex(x => x.serviceName === s.serviceName)
    if (idx >= 0) {
      this.services[idx] = s
    } else {
      this.services.push(s)
    }
  }

  private remove(serviceName: string): void {
    const idx = this.services.findIndex(x => x.serviceName === serviceName)
    if (idx >= 0) {
      this.services.splice(idx, 1)
    }
  }
}

export const hostDiscovery = new HostDiscovery()
