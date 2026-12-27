// Plugin de VPN do Cloud LARP (Android).
// Derivado de tauri-plugin-vpnservice do repositório EasyTier v2.7.2 (LGPL-3.0).
package com.plugin.vpnservice

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.VpnService
import android.os.Build
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONArray

@InvokeArg
class StartVpnArgs {
    var ipv4Addr: String? = null
    var ipv4Addrs: Array<String> = emptyArray()
    var routes: Array<String> = emptyArray()
    var dns: String? = null
    var disallowedApplications: Array<String> = emptyArray()
    var mtu: Int? = null
}

@TauriPlugin
class VpnServicePlugin(private val activity: Activity) : Plugin(activity) {
    override fun load(webView: WebView) {
        TauriVpnService.triggerCallback = { event, data ->
            trigger(event, data)
        }
    }

    @Command
    fun prepareVpn(invoke: Invoke) {
        activity.runOnUiThread {
            val pending = VpnService.prepare(activity)
            if (pending != null) {
                startActivityForResult(invoke, pending, "onPrepareVpnResult")
                return@runOnUiThread
            }
            val ret = JSObject()
            ret.put("granted", true)
            invoke.resolve(ret)
        }
    }

    @ActivityCallback
    fun onPrepareVpnResult(invoke: Invoke, result: ActivityResult) {
        val ret = JSObject()
        ret.put("granted", result.resultCode == Activity.RESULT_OK)
        invoke.resolve(ret)
    }

    @Command
    fun startVpn(invoke: Invoke) {
        val args = invoke.parseArgs(StartVpnArgs::class.java)
        activity.runOnUiThread {
            requestNotificationPermissionIfNeeded()
            val ret = JSObject()
            if (VpnService.prepare(activity) != null) {
                ret.put("errorMsg", "need_prepare")
                invoke.resolve(ret)
                return@runOnUiThread
            }

            TauriVpnService.self?.disconnectQuietly()

            val intent = Intent(activity, TauriVpnService::class.java)
            intent.putExtra(TauriVpnService.IPV4_ADDR, args.ipv4Addr)
            intent.putExtra(TauriVpnService.IPV4_ADDRS, args.ipv4Addrs)
            intent.putExtra(TauriVpnService.ROUTES, args.routes)
            intent.putExtra(TauriVpnService.DNS, args.dns)
            intent.putExtra(TauriVpnService.DISALLOWED_APPLICATIONS, args.disallowedApplications)
            intent.putExtra(TauriVpnService.MTU, args.mtu)

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                activity.startForegroundService(intent)
            } else {
                activity.startService(intent)
            }
            invoke.resolve(ret)
        }
    }

    @Command
    fun stopVpn(invoke: Invoke) {
        activity.runOnUiThread {
            TauriVpnService.self?.disconnectQuietly()
            activity.stopService(Intent(activity, TauriVpnService::class.java))
            invoke.resolve(JSObject())
        }
    }

    @Command
    fun getVpnStatus(invoke: Invoke) {
        val ret = JSObject()
        ret.put("running", TauriVpnService.self != null)
        ret.put("ipv4Addr", TauriVpnService.ipv4Addr)
        ret.put("ipv4Addrs", JSONArray(TauriVpnService.ipv4Addrs))
        ret.put("routes", JSONArray(TauriVpnService.routes))
        ret.put("dns", TauriVpnService.dns)
        invoke.resolve(ret)
    }

    private fun requestNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            return
        }
        if (activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) {
            return
        }
        activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 42)
    }
}
