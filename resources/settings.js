// Settings page JavaScript
// Handles all settings interactions and IPC communication

(function() {
    'use strict';

    // State
    let currentSection = 'general';
    let debounceTimers = {};

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        initSidebar();
        initFormHandlers();
        initThemeControls();
        loadSettings();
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

    function initFormHandlers() {
        // Toggle switches
        document.querySelectorAll('.toggle input[type="checkbox"]').forEach(toggle => {
            toggle.addEventListener('change', (e) => {
                const settingId = e.target.id;
                const value = e.target.checked;
                saveSetting(settingId, value);
            });
        });

        // Select dropdowns
        document.querySelectorAll('.select-wrapper select').forEach(select => {
            select.addEventListener('change', (e) => {
                const settingId = e.target.id;
                const value = e.target.value;
                saveSetting(settingId, value);
            });
        });

        // Input fields
        document.querySelectorAll('.input-field').forEach(input => {
            input.addEventListener('blur', (e) => {
                const settingId = e.target.id;
                const value = e.target.value;
                saveSetting(settingId, value);
            });
        });

        // Font size slider
        const fontSize = document.getElementById('fontSize');
        const fontSizeValue = document.getElementById('fontSizeValue');
        if (fontSize && fontSizeValue) {
            fontSize.addEventListener('input', (e) => {
                fontSizeValue.textContent = e.target.value + 'px';
                debouncedSave('fontSize', e.target.value);
            });
        }

        // Accent color picker
        const accentColor = document.getElementById('accentColor');
        const accentPreview = document.getElementById('accentPreview');
        if (accentColor && accentPreview) {
            accentColor.addEventListener('input', (e) => {
                accentPreview.style.background = e.target.value;
                debouncedSave('accentColor', e.target.value);
            });
        }
    }

    function initThemeControls() {
        // Theme changes are handled via form handlers
    }

    async function loadSettings() {
        try {
            if (window.neu && window.neu.config) {
                const browserConfig = await window.neu.config.get('browser');
                const adblockConfig = await window.neu.config.get('adblock');
                const privacyConfig = await window.neu.config.get('privacy');
                const uiConfig = await window.neu.config.get('ui');

                applyBrowserConfig(browserConfig);
                applyAdblockConfig(adblockConfig);
                applyPrivacyConfig(privacyConfig);
                applyUiConfig(uiConfig);
            }
        } catch (e) {
            console.warn('Failed to load settings:', e);
        }
    }

    function applyBrowserConfig(config) {
        if (!config) return;
        setValue('startupBehavior', config.startup || 'newtab');
        setValue('homepageUrl', config.homepage || 'https://search.brave.com');
        setChecked('newTabsAtEnd', config.new_tabs_at_end !== false);
        setChecked('openLinksInBackground', config.open_links_in_background !== false);
        setChecked('closeWindowWithLastTab', config.close_window_with_last_tab !== false);
        setValue('downloadPath', config.downloads?.directory || '');
        setChecked('askEachDownload', config.downloads?.ask_each_time === true);
    }

    function applyAdblockConfig(config) {
        if (!config) return;
        setChecked('adblockEnabled', config.enabled !== false);
        setChecked('cosmeticFiltering', config.cosmetic_filtering !== false);
        setChecked('blockThirdPartyScripts', config.block_third_party_scripts === true);
        setChecked('blockFingerprinting', config.block_fingerprinting !== false);
    }

    function applyPrivacyConfig(config) {
        if (!config) return;
        setChecked('doNotTrack', config.do_not_track !== false);
        setChecked('globalPrivacyControl', config.global_privacy_control !== false);
        setChecked('blockThirdPartyCookies', config.block_third_party_cookies !== false);
        setChecked('blockAllCookies', config.block_all_cookies === true);
        setChecked('clearCookiesOnExit', config.clear_cookies_on_exit === true);
        setChecked('httpsUpgrade', config.https_upgrade !== false);
        setChecked('verifyCertificates', true);
    }

    function applyUiConfig(config) {
        if (!config) return;
        setValue('themeMode', config.theme || 'system');
        setValue('accentColor', config.accent_color || '#1a73e8');
        setValue('fontSize', config.font_size || 14);
        setValue('fontFamily', config.font_family || 'system');
        setChecked('showBookmarksBar', config.show_bookmarks_bar !== false);
        setChecked('compactMode', config.compact_mode === true);
    }

    function setValue(id, value) {
        const el = document.getElementById(id);
        if (el) {
            if (el.type === 'checkbox') {
                el.checked = value;
            } else {
                el.value = value;
            }
            // Update dependent UI
            if (id === 'fontSize') {
                const valEl = document.getElementById('fontSizeValue');
                if (valEl) valEl.textContent = value + 'px';
            }
            if (id === 'accentColor') {
                const preview = document.getElementById('accentPreview');
                if (preview) preview.style.background = value;
            }
        }
    }

    function setChecked(id, value) {
        const el = document.getElementById(id);
        if (el && el.type === 'checkbox') {
            el.checked = value;
        }
    }

    function getValue(id) {
        const el = document.getElementById(id);
        if (!el) return null;
        if (el.type === 'checkbox') return el.checked;
        return el.value;
    }

    function saveSetting(key, value) {
        // Debounce rapid changes
        if (debounceTimers[key]) {
            clearTimeout(debounceTimers[key]);
        }
        debounceTimers[key] = setTimeout(() => {
            sendConfigUpdate(key, value);
        }, 300);
    }

    function debouncedSave(key, value) {
        if (debounceTimers[key]) {
            clearTimeout(debounceTimers[key]);
        }
        debounceTimers[key] = setTimeout(() => {
            sendConfigUpdate(key, value);
        }, 500);
    }

    async function sendConfigUpdate(key, value) {
        try {
            if (window.neu && window.neu.config) {
                await window.neu.config.set(key, value);
                console.log('Setting saved:', key, value);
            }
        } catch (e) {
            console.warn('Failed to save setting:', key, e);
        }
    }

    // Expose for debugging
    window.__NEU_SETTINGS__ = {
        loadSettings,
        saveSetting,
        switchSection,
    };

})();