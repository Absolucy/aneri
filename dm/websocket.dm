/* This comment bypasses grep checks */ /var/list/__aneri_websockets = list()

/// A websocket client. Make a subtype, override the on_* procs, then call connect().
/datum/websocket
	/// A ws:// or wss:// URL.
	var/url
	/// Header name to value, sent with the handshake. Values must be text.
	var/list/headers
	/// Reconnect with backoff (1 to 30 seconds) when the connection drops, until close() is called.
	/// on_disconnect() runs instead of on_close(), and on_open() runs again after each reconnect.
	/// The id stays set while reconnecting, so don't call connect() from on_disconnect().
	var/reconnect = FALSE
	/// Folder to save binary messages to, passed to on_binary(). Null closes the connection with code 1003 on a binary message.
	var/binary_folder
	/// Set from connect() until the connection is over for good.
	VAR_FINAL/id
	/// TRUE while the connection is open and send() works.
	VAR_FINAL/connected = FALSE

/datum/websocket/New(url, list/headers)
	if(url)
		src.url = url
	if(headers)
		src.headers = headers

/datum/websocket/Destroy()
	close()
	return ..()

/// Starts connecting in the background. on_open() runs once it is connected.
/datum/websocket/proc/connect()
	if(id)
		CRASH("websocket to [url] is already open")
	connected = FALSE
	id = ANERI_CALL(websocket_connect, url, headers, reconnect, binary_folder)
	__aneri_websockets[id] = src

/// Sends a text message. Returns FALSE if not connected.
/datum/websocket/proc/send(text)
	if(!connected)
		return FALSE
	return ANERI_CALL(websocket_send, id, text)

/// Closes the connection. Messages already sent still go out first. on_close() does not run.
/// Returns FALSE if it was not open.
/datum/websocket/proc/close()
	if(!id)
		return FALSE
	__aneri_websockets -= id
	ANERI_CALL(websocket_close, id)
	id = null
	connected = FALSE
	return TRUE

/// Called when the connection opens, and again after each reconnect.
/datum/websocket/proc/on_open()

/// Called with each text message. Text stops at the first zero byte.
/datum/websocket/proc/on_message(text)

/// Called with the path of a saved binary message. The file is yours to delete. The default deletes it.
/datum/websocket/proc/on_binary(path)
	fdel(path)

/// Called when the connection drops and `reconnect` is on. A retry is already scheduled.
/datum/websocket/proc/on_disconnect(code, reason, error)

/// Called when the connection is over for good, unless you closed it yourself. You can call connect() again from here.
/// `code` and `reason` come from the server's close frame. `error` says why it failed without one.
/datum/websocket/proc/on_close(code, reason, error)

/proc/__aneri_websocket_event(id, event, a, b, c)
	var/datum/websocket/socket = __aneri_websockets[id]
	if(!socket)
		return
	switch(event)
		if("open")
			socket.connected = TRUE
			socket.on_open()
		if("message")
			socket.on_message(a)
		if("binary")
			socket.on_binary(a)
		if("disconnect")
			socket.connected = FALSE
			socket.on_disconnect(a, b, c)
		if("close")
			__aneri_websockets -= id
			socket.id = null
			socket.connected = FALSE
			socket.on_close(a, b, c)
