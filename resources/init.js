// neu-browser initialization script
// Injected into every WebView for IPC and adblock integration

(function() {
    'use strict';

    // IPC communication
    window.neu = {
        _pending: new Map(),
        _eventListeners: new Map(),

        // Send message to host
        send: function(method, params) {
            return new Promise((resolve, reject) => {
                const id = 'ipc_' + Date.now() + '_' + Math.random().toString(36).substr(2, 9);
                const message = { id, method, params, type: 'neu-ipc-request' };

                const timeout = setTimeout(() => {
                    this._pending.delete(id);
                    reject(new Error('IPC timeout: ' + method));
                }, 30000);

                this._pending.set(id, { resolve, reject, timeout });

                // Send via chrome.webview.postMessage (wry)
                if (window.chrome && window.chrome.webview) {
                    window.chrome.webview.postMessage(message);
                } else if (window.webkit && window.webkit.messageHandlers) {
                    window.webkit.messageHandlers.neu.postMessage(message);
                } else {
                    // Fallback for testing
                    console.warn('No IPC channel available');
                    reject(new Error('No IPC channel'));
                }
            });
        },

        // Handle response from host
        _handleResponse: function(response) {
            const pending = this._pending.get(response.id);
            if (pending) {
                clearTimeout(pending.timeout);
                this._pending.delete(response.id);
                if (response.error) {
                    pending.reject(new Error(response.error.message));
                } else {
                    pending.resolve(response.result);
                }
            }
        },

        // Event system
        on: function(event, callback) {
            if (!this._eventListeners.has(event)) {
                this._eventListeners.set(event, new Set());
            }
            this._eventListeners.get(event).add(callback);
        },

        off: function(event, callback) {
            if (this._eventListeners.has(event)) {
                this._eventListeners.get(event).delete(callback);
            }
        },

        emit: function(event, data) {
            if (this._eventListeners.has(event)) {
                this._eventListeners.get(event).forEach(cb => cb(data));
            }
        },

        // Adblock API
        adblock: {
            getStats: function() {
                return window.neu.send('adblock.getStats', {});
            },
            getFiltersForUrl: function(url) {
                return window.neu.send('adblock.getFiltersForUrl', { url });
            },
            isAllowlisted: function(url) {
                return window.neu.send('adblock.isAllowlisted', { url });
            },
            addAllowlist: function(domain) {
                return window.neu.send('adblock.addAllowlist', { domain });
            },
            removeAllowlist: function(domain) {
                return window.neu.send('adblock.removeAllowlist', { domain });
            },
            getAllowlist: function() {
                return window.neu.send('adblock.getAllowlist', {});
            },
            addCustomRule: function(rule) {
                return window.neu.send('adblock.addCustomRule', { rule });
            },
            removeCustomRule: function(rule) {
                return window.neu.send('adblock.removeCustomRule', { rule });
            },
            getCustomRules: function() {
                return window.neu.send('adblock.getCustomRules', {});
            },
        },

        // Config API
        config: {
            get: function(key) {
                return window.neu.send('config.get', { key });
            },
            set: function(section, field, value) {
                return window.neu.send('config.set', { section, field, value });
            },
        },

        // Shields API (per-site adblock/shields state)
        shields: {
            get: function() {
                return window.neu.send('shields.getState', {});
            },
            set: function(field, value) {
                return window.neu.send('shields.set', { field, value });
            },
        },

        // Tab API
        tab: {
            getInfo: function() {
                return window.neu.send('tab.getInfo', {});
            },
            navigate: function(url) {
                return window.neu.send('tab.navigate', { url });
            },
            goBack: function() {
                return window.neu.send('tab.goBack', {});
            },
            goForward: function() {
                return window.neu.send('tab.goForward', {});
            },
            reload: function(bypassCache) {
                return window.neu.send('tab.reload', { bypassCache });
            },
        },

        // Window API
        window: {
            create: function(title) {
                return window.neu.send('window.create', { title });
            },
            close: function(windowId) {
                return window.neu.send('window.close', { windowId });
            },
            getAll: function() {
                return window.neu.send('window.getAll', {});
            },
        },

        // Downloads API
        downloads: {
            getAll: function() {
                return window.neu.send('downloads.getAll', {});
            },
        },

        // History API
        history: {
            getAll: function(limit) {
                return window.neu.send('history.getAll', { limit });
            },
        },

        // Bookmarks API
        bookmarks: {
            getAll: function() {
                return window.neu.send('bookmarks.getAll', {});
            },
        },

        // UI API
        ui: {
            getTheme: function() {
                return window.neu.send('ui.getTheme', {});
            },
            setTheme: function(theme) {
                return window.neu.send('ui.setTheme', { theme });
            },
        },

        // System API
        system: {
            getInfo: function() {
                return window.neu.send('system.getInfo', {});
            },
        },
    };

    // Listen for responses from host
    window.addEventListener('message', function(event) {
        if (event.data && event.data.type === 'neu-ipc-response') {
            window.neu._handleResponse(event.data.payload);
        }
    });

    // Override console methods to forward to host
    const originalConsole = {
        log: console.log.bind(console),
        info: console.info.bind(console),
        warn: console.warn.bind(console),
        error: console.error.bind(console),
        debug: console.debug.bind(console),
    };

    ['log', 'info', 'warn', 'error', 'debug'].forEach(level => {
        console[level] = function(...args) {
            originalConsole[level](...args);
            if (window.neu) {
                window.neu.emit('console', { level, message: args.join(' ') });
            }
        };
    });

    // Notify host that WebView is ready
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', () => {
            window.neu.emit('webview-ready', {});
        });
    } else {
        window.neu.emit('webview-ready', {});
    }

    // Expose for debugging
    window.__NEU_IPC__ = window.neu;

})();