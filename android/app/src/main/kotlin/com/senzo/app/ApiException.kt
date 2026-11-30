package com.senzo.app

import java.io.IOException

/** A user-facing failure while talking to an add-on or its directory. */
class ApiException(message: String) : IOException(message)
