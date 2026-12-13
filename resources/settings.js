// Settings page JavaScript
// Handles all settings interactions and IPC communication

(function() {
    'use strict';

    // State
    let currentSection = 'general';
    let debounceTimers = {};

    // Element id -> config section/field. Only these persist; other
    // controls have no backing config yet and stay local.
    const CONFIG_FIELDS = {
        homepageUrl: ['browser', 'homepage'],
        doNotTrack: ['browser', 'do_not_track'],
        themeMode: ['window', 'theme'],
        adblockEnabled: ['adblock', 'enabled'],
        adblockLevel: ['adblock', 'level'],
        cosmeticFiltering: ['adblock', 'cosmetic_filtering'],
        scriptlets: ['adblock', 'scriptlets'],
        blockThirdPartyScripts: ['adblock', 'block_scripts'],
        blockFingerprinting: ['adblock', 'block_fingerprinting'],
    };

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        initSidebar();
        initSaveHandlers();
        loadSettings();

        // Honor ?section= deep links (e.g. neu://settings/?section=adblock)
        const requestedSection = new URLSearchParams(window.location.search).get('section');
        if (requestedSection) switchSection(requestedSection);
    });

    function initSidebar() {
        const sidebarItems = document.querySelectorAll('.sidebar-item');
        sidebarItems.forEach(item => {
            item.addEventListener('click', () => {
                const section = item.dataset.section;
                if (section) {
                    switchSection(section);
                }
            });
        });
    }

    function switchSection(sectionId) {
        // Update sidebar
        document.querySelectorAll('.sidebar-item').forEach(item => {
            item.classList.toggle('active', item.dataset.section === sectionId);
        });

        // Update content
        document.querySelectorAll('.section').forEach(section => {
            section.classList.toggle('active', section.id === sectionId);
        });

        currentSection = sectionId;
    }

    // Persist a control change to the matching config section
    function saveSetting(id, value) {
        const mapping = CONFIG_FIELDS[id];
        if (!mapping || !window.neu || !window.neu.config) return;

        const [section, field] = mapping;
        if (debounceTimers[id]) clearTimeout(debounceTimers[id]);
        debounceTimers[id] = setTimeout(() => {
            sendConfigUpdate(section, field, value);
        }, 300);
    }

    async function sendConfigUpdate(section, field, value) {
        try {
            await window.neu.config.set(section, field, value);
            console.log('Setting saved:', section + '.' + field, value);
        } catch (e) {
            console.warn('Failed to save setting:', section + '.' + field, e);
        }
    }

    function initSaveHandlers() {
        Object.keys(CONFIG_FIELDS).forEach(id => {
            const el = document.getElementById(id);
            if (!el) return;
            el.addEventListener('change', (e) => {
                if (id === 'adblockLevel') syncAggressiveState();
                saveSetting(id, getValue(id));
            });
        });

        // Homepage saves on blur like an input field
        const homepage = document.getElementById('homepageUrl');
        if (homepage) {
            homepage.addEventListener('blur', () => saveSetting('homepageUrl', homepage.value));
        }
    }

    // Element value helpers
    function setValue(id, value) {
        const el = document.getElementById(id);
        if (!el) return;
        if (el.type === 'checkbox') {
            el.checked = value === true;
        } else {
            el.value = value;
        }
        if (id === 'fontSize') {
            const valEl = document.getElementById('fontSizeValue');
            if (valEl) valEl.textContent = value + 'px';
        }
        if (id === 'accentColor') {
            const preview = document.getElementById('accentPreview');
            if (preview) preview.style.background = value;
        }
    }

    function setChecked(id, value) {
        const el = document.getElementById(id);
        if (el && el.type === 'checkbox') el.checked = value === true;
    }

    function getValue(id) {
        const el = document.getElementById(id);
        if (!el) return null;
        if (el.type === 'checkbox') return el.checked;
        return el.value;
    }

    async function loadSettings() {
        try {
            if (window.neu && window.neu.config) {
                const browserConfig = await window.neu.config.get('browser');
                const adblockConfig = await window.neu.config.get('adblock');
                const windowConfig = await window.neu.config.get('window');

                applyBrowserConfig(browserConfig);
                applyAdblockConfig(adblockConfig);
                applyWindowConfig(windowConfig);
            }

            if (window.neu && window.neu.adblock) {
                const stats = await window.neu.adblock.getStats();
                updateAdblockStats(stats);
            }

            renderFilterLists();
            loadAllowlist();
        } catch (e) {
            console.warn('Failed to load settings:', e);
        }
    }

    function applyBrowserConfig(config) {
        if (!config) return;
        setValue('homepageUrl', config.homepage || 'https://search.brave.com');
        setChecked('doNotTrack', config.do_not_track !== false);
    }

    function applyAdblockConfig(config) {
        if (!config) return;
        setChecked('adblockEnabled', config.enabled !== false);
        setChecked('cosmeticFiltering', config.cosmetic_filtering !== false);
        setChecked('scriptlets', config.scriptlets !== false);
        setChecked('blockThirdPartyScripts', config.block_scripts === true);
        setChecked('blockFingerprinting', config.block_fingerprinting === true);
        setValue('adblockLevel', config.level || 'standard');
        syncAggressiveState();
    }

    function applyWindowConfig(config) {
        if (!config) return;
        setValue('themeMode', config.theme || 'system');
    }

    // Aggressive level forces script/fingerprinting blocking on
    function syncAggressiveState() {
        const aggressive = getValue('adblockLevel') === 'aggressive';
        ['blockThirdPartyScripts', 'blockFingerprinting'].forEach(id => {
            const el = document.getElementById(id);
            if (!el) return;
            el.disabled = aggressive;
            if (aggressive) el.checked = true;
        });
    }

    function updateAdblockStats(stats) {
        const elements = {
            blocked: document.getElementById('statBlocked'),
            allowed: document.getElementById('statAllowed'),
            cosmetic: document.getElementById('statCosmetic'),
            scriptlets: document.getElementById('statScriptlets')
        };

        if (elements.blocked) elements.blocked.textContent = (stats.requestsBlocked || 0).toLocaleString();
        if (elements.allowed) elements.allowed.textContent = Math.max(0, (stats.checked || 0) - (stats.requestsBlocked || 0)).toLocaleString();
        if (elements.cosmetic) elements.cosmetic.textContent = (stats.selectorsInjected || 0).toLocaleString();
        if (elements.scriptlets) elements.scriptlets.textContent = (stats.scriptletsInjected || 0).toLocaleString();
    }

    function renderFilterLists() {
        const container = document.getElementById('filterListsContainer');
        if (!container) return;

        // Default lists for display
        const lists = [
            { name: 'Brave Filters', url: 'brave-filter-list.txt', enabled: true, rules: 15000, autoUpdate: true },
            { name: 'EasyList', url: 'easylist.txt', enabled: true, rules: 75000, autoUpdate: true },
            { name: 'EasyPrivacy', url: 'easyprivacy.txt', enabled: true, rules: 15000, autoUpdate: true },
            { name: 'uBlock Filters', url: 'filters.txt', enabled: true, rules: 50000, autoUpdate: true },
            { name: 'uBlock Badware', url: 'badware.txt', enabled: true, rules: 5000, autoUpdate: true },
            { name: 'uBlock Annoyances', url: 'annoyances.txt', enabled: true, rules: 8000, autoUpdate: true },
        ];

        container.innerHTML = lists.map(list => `
            <div class="filter-list">
                <div class="filter-list-info">
                    <span>${list.name}</span>
                    <span style="color: var(--text-muted); font-size: 0.85rem;">${list.rules.toLocaleString()} rules</span>
                </div>
                <div class="filter-list-status">
                    <span class="status-badge ${list.enabled ? 'status-enabled' : 'status-disabled'}">
                        ${list.enabled ? 'Enabled' : 'Disabled'}
                    </span>
                    <div class="filter-list-actions">
                        <button class="icon-btn" title="Edit" onclick="editFilterList('${list.name}')">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                                <path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/>
                                <path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"/>
                            </svg>
                        </button>
                        <button class="icon-btn" title="Toggle" onclick="toggleFilterList('${list.name}')">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                                <circle cx="12" cy="12" r="10"/>
                                <path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>
                            </svg>
                        </button>
                    </div>
                </div>
            </div>
        `).join('');
    }

    async function loadAllowlist() {
        try {
            if (window.neu && window.neu.adblock) {
                const list = await window.neu.adblock.getAllowlist();
                renderAllowlist(Array.isArray(list) ? list : []);
            }
        } catch (e) {
            renderAllowlist([]);
        }
    }

    function renderAllowlist(allowlist) {
        const container = document.getElementById('allowlistContainer');
        if (!container) return;

        if (allowlist.length === 0) {
            container.innerHTML = '<p style="color: var(--text-muted); font-size: 0.9rem;">No sites in allowlist</p>';
            return;
        }

        container.innerHTML = allowlist.map(domain => `
            <div class="filter-list" style="padding: 8px 0;">
                <span>${escapeHtml(domain)}</span>
                <button class="icon-btn" title="Remove" data-domain="${escapeHtml(domain)}">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                        <line x1="18" y1="6" x2="6" y2="18"/>
                        <line x1="6" y1="6" x2="18" y2="18"/>
                    </svg>
                </button>
            </div>
        `).join('');

        container.querySelectorAll('button[data-domain]').forEach(button => {
            button.addEventListener('click', () => removeFromAllowlist(button.dataset.domain));
        });
    }

    function escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        return div.innerHTML;
    }

    async function addToAllowlist() {
        const input = document.getElementById('allowlistInput');
        const domain = input.value.trim().toLowerCase();
        if (!domain) return;

        try {
            if (window.neu && window.neu.adblock) {
                await window.neu.adblock.addAllowlist(domain);
            }
            input.value = '';
            loadAllowlist();
        } catch (e) {
            console.warn('Failed to add domain:', domain, e);
        }
    }

    async function removeFromAllowlist(domain) {
        try {
            if (window.neu && window.neu.adblock) {
                await window.neu.adblock.removeAllowlist(domain);
            }
            loadAllowlist();
        } catch (e) {
            console.warn('Failed to remove domain:', domain, e);
        }
    }

    function addCustomFilterList() {
        const url = prompt('Enter filter list URL:');
        if (!url) return;

        const name = prompt('Enter name for this list:') || new URL(url).hostname;
        if (!name) return;

        // Would send to host via IPC
        console.log('Add custom filter list:', { name, url });
    }

    function toggleFilterList(name) {
        console.log('Toggle filter list:', name);
    }

    function editFilterList(name) {
        console.log('Edit filter list:', name);
    }

    function addSearchEngine() {
        console.log('Add search engine');
    }

    function checkForUpdates() {
        alert('Update check not implemented in this demo');
    }

    function viewLogs() {
        alert('Log viewer not implemented in this demo');
    }

    function resetSettings() {
        if (confirm('Reset all settings to defaults?')) {
            console.log('Reset settings');
        }
    }

    // Expose for debugging
    window.__NEU_SETTINGS__ = {
        loadSettings,
        saveSetting,
        switchSection,
    };

})();
