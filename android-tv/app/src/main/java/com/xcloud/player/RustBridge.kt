package com.xcloud.player

/**
 * Rust 共享核心 JNI 桥。native 库由 core  crate 以 cdylib 交叉编译产出。
 */
object RustBridge {
    init {
        System.loadLibrary("xcp_core")
    }

    @JvmStatic
    private external fun nativeInit(dataDir: String)

    @JvmStatic
    private external fun nativeInvoke(request: String): String

    fun init(dataDir: String) = nativeInit(dataDir)

    fun invoke(command: String, payload: String = "{}"): String {
        val request = """{"command":"$command","payload":$payload}"""
        return nativeInvoke(request)
    }

    fun invokeRaw(request: String): String = nativeInvoke(request)
}
