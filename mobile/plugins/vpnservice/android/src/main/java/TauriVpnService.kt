// Serviço de VPN do Cloud LARP (Android).
// Derivado de tauri-plugin-vpnservice do repositório EasyTier v2.7.2 (LGPL-3.0).
package com.plugin.vpnservice

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.os.ParcelFileDescriptor
import androidx.core.app.NotificationCompat
import app.tauri.plugin.JSObject

class TauriVpnService : VpnService() {
    companion object {
        @JvmField var triggerCallback: (String, JSObject) -> Unit = { _, _ -> }
        @JvmField var self: TauriVpnService? = null
        @JvmField var ipv4Addr: String? = null
        @JvmField var ipv4Addrs: Array<String> = emptyArray()
        @JvmField var routes: Array<String> = emptyArray()
        @JvmField var dns: String? = null

        const val IPV4_ADDR = "IPV4_ADDR"
        const val IPV4_ADDRS = "IPV4_ADDRS"
        const val ROUTES = "ROUTES"
        const val DNS = "DNS"
        const val DISALLOWED_APPLICATIONS = "DISALLOWED_APPLICATIONS"
        const val MTU = "MTU"

        const val ACTION_STOP = "com.cloudlarp.vpn.ACTION_STOP"
        private const val NOTIFICATION_CHANNEL_ID = "cloud_larp_vpn_channel"
        private const val NOTIFICATION_ID = 1357
    }

    private var vpnInterface: ParcelFileDescriptor? = null

    override fun onCreate() {
        super.onCreate()
        self = this
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        val args = intent?.extras
        ipv4Addrs = getIpv4Addrs(args)
        if (ipv4Addrs.isEmpty()) {
            stopSelf(startId)
            return START_NOT_STICKY
        }
        startVpnForegroundService()
        ipv4Addr = ipv4Addrs.firstOrNull()
        routes = args?.getStringArray(ROUTES) ?: emptyArray()
        dns = args?.getString(DNS)

        return try {
            vpnInterface = createVpnInterface(args)
            val eventData = JSObject()
            eventData.put("fd", vpnInterface!!.fd)
            triggerCallback("vpn_service_start", eventData)
            START_STICKY
        } catch (e: Exception) {
            val errorData = JSObject()
            errorData.put("error", e.message ?: "Falha ao criar interface VPN")
            triggerCallback("vpn_service_error", errorData)
            stopSelf(startId)
            START_NOT_STICKY
        }
    }

    override fun onDestroy() {
        disconnectQuietly()
        stopForeground(STOP_FOREGROUND_REMOVE)
        if (self == this) {
            self = null
        }
        super.onDestroy()
    }

    override fun onRevoke() {
        disconnectQuietly()
        stopForeground(STOP_FOREGROUND_REMOVE)
        if (self == this) {
            self = null
        }
        super.onRevoke()
    }

    /** Fecha a TUN e emite o evento de parada, sem encerrar o serviço. */
    fun disconnectQuietly() {
        val iface = vpnInterface
        if (self == this && iface != null) {
            triggerCallback("vpn_service_stop", JSObject())
            try {
                iface.close()
            } catch (_: Exception) {
            }
            vpnInterface = null
        }
        clearStatus()
    }

    private fun clearStatus() {
        ipv4Addr = null
        ipv4Addrs = emptyArray()
        routes = emptyArray()
        dns = null
    }

    private fun startVpnForegroundService() {
        createNotificationChannel()

        val launchIntent = packageManager.getLaunchIntentForPackage(packageName)?.apply {
            addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        val contentIntent = launchIntent?.let {
            PendingIntent.getActivity(
                this,
                0,
                it,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }

        val stopIntent = Intent(this, TauriVpnService::class.java).setAction(ACTION_STOP)
        val stopPendingIntent = PendingIntent.getService(
            this,
            1,
            stopIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        val notification = NotificationCompat.Builder(this, NOTIFICATION_CHANNEL_ID)
            .setSmallIcon(android.R.drawable.ic_lock_lock)
            .setContentTitle("Cloud LARP")
            .setContentText("VPN ativa")
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, "Desconectar", stopPendingIntent)
            .apply { contentIntent?.let(::setContentIntent) }
            .build()

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE,
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                NOTIFICATION_CHANNEL_ID,
                "Conexão VPN",
                NotificationManager.IMPORTANCE_LOW,
            )
            getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        }
    }

    private fun getIpv4Addrs(args: Bundle?): Array<String> {
        val fromArray = args
            ?.getStringArray(IPV4_ADDRS)
            ?.filter { it.isNotBlank() }
            ?.toTypedArray()
            ?: emptyArray()
        if (fromArray.isNotEmpty()) {
            return fromArray
        }
        return listOfNotNull(args?.getString(IPV4_ADDR)?.takeIf { it.isNotBlank() }).toTypedArray()
    }

    private fun createVpnInterface(args: Bundle?): ParcelFileDescriptor {
        val builder = Builder()
            .setSession("Cloud LARP")
            .setBlocking(false)

        val mtu = args?.getInt(MTU) ?: 1300
        builder.setMtu(mtu)

        for (addr in getIpv4Addrs(args)) {
            val parts = addr.split("/")
            if (parts.size != 2) throw IllegalArgumentException("Endereço IPv4 inválido: $addr")
            builder.addAddress(parts[0], parts[1].toInt())
        }

        for (route in args?.getStringArray(ROUTES) ?: emptyArray()) {
            val parts = route.split("/")
            if (parts.size != 2) throw IllegalArgumentException("Rota inválida: $route")
            builder.addRoute(parts[0], parts[1].toInt())
        }

        args?.getString(DNS)?.takeIf { it.isNotBlank() }?.let { builder.addDnsServer(it) }

        val disallowed = (args?.getStringArray(DISALLOWED_APPLICATIONS) ?: emptyArray())
            .filter { it.isNotBlank() }
            .toMutableSet()
        disallowed.add(packageName)
        for (app in disallowed) {
            try {
                builder.addDisallowedApplication(app)
            } catch (_: Exception) {
            }
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            builder.setMetered(false)
        }

        return builder.establish() ?: throw IllegalStateException("Falha ao iniciar VpnService")
    }
}
