package app.foundation.driver

import app.foundation.proto.ProtoCalls
import app.foundation.proto.Watched
import app.foundation.proto.accounts.NewDevice
import app.foundation.proto.sync.Event
import app.foundation.sdk.EventListener
import app.foundation.sdk.Sdk
import app.foundation.sdk.SecretStore
import com.squareup.wire.ProtoAdapter
import kotlin.uuid.ExperimentalUuidApi
import kotlin.uuid.Uuid
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.map

/** The driver of the real app, and the switch for when it goes to the background. */
class RunningDriver internal constructor(val driver: Driver, private val sdk: Sdk) : AutoCloseable {
    fun setActive(active: Boolean) = sdk.setActive(active)

    override fun close() = sdk.close()
}

internal fun startDriver(
    serverUrl: String,
    folder: String,
    secrets: SecretStore,
    device: NewDevice,
    preferences: Preferences,
    browser: Browser,
    files: Files,
): RunningDriver {
    val events = Events()
    val listener = object : EventListener {
        override fun onEvent(event: ByteArray) = events.tell(Event.ADAPTER.decode(event))
    }
    val sdk = Sdk(serverUrl, folder, secrets, listener)
    val calls = SdkCalls(sdk, events)
    return RunningDriver(Driver(calls, events, device, preferences, browser, files, calls), sdk)
}

@OptIn(ExperimentalUuidApi::class)
private class SdkCalls(private val sdk: Sdk, private val events: Events) : ProtoCalls, RawCalls {
    // The SDK keeps commands in the order in which they are made.
    private fun newId() = Uuid.generateV7().toString()

    override suspend fun send(feature: String, method: String, payload: ByteArray): ByteArray {
        val id = newId()
        val report = events.first(id) { sdk.send(id, feature, method, payload) }
        report.refusal?.let { throw Refused(it.key, it.details) }
        return report.answer.toByteArray()
    }

    override fun watch(feature: String, method: String, payload: ByteArray): Flow<Watched<ByteArray>> = flow {
        val id = newId()
        val reports = events.all(id, { sdk.watch(id, feature, method, payload) }, { sdk.unwatch(id) })
        emitAll(
            reports.map { report ->
                val refusal = report.refusal
                if (refusal == null) Watched(report.answer.toByteArray()) else Watched(problem = refusal.key)
            },
        )
    }

    override suspend fun <Q : Any, R : Any> call(
        feature: String,
        method: String,
        request: Q,
        encode: ProtoAdapter<Q>,
        decode: ProtoAdapter<R>,
    ): R {
        val id = newId()
        val report = events.first(id) { sdk.send(id, feature, method, encode.encode(request)) }
        report.refusal?.let { throw Refused(it.key, it.details) }
        return decode.decode(report.answer)
    }

    override fun <Q : Any, R : Any> watch(
        feature: String,
        method: String,
        request: Q,
        encode: ProtoAdapter<Q>,
        decode: ProtoAdapter<R>,
    ): Flow<Watched<R>> = flow {
        val id = newId()
        val reports = events.all(id, { sdk.watch(id, feature, method, encode.encode(request)) }, { sdk.unwatch(id) })
        emitAll(
            reports.map { report ->
                val refusal = report.refusal
                if (refusal == null) Watched(decode.decode(report.answer)) else Watched(problem = refusal.key)
            },
        )
    }
}
