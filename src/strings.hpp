#pragma once

#include "model.hpp"
#include <array>

namespace shelf {

enum class Text {
    open_shelf, manage, appearance, panel_options, language, startup, about, exit,
    system, light, dark, quick_hover, longer_hover, click_only,
    pin_selected, browse, refresh, move_up, move_down, remove, close, search,
    settings_missing, catalogue_loading, catalogue_unavailable, no_matches, installed, pinned, pin_count,
    duplicate, local_apps, browse_title, local_only, empty_shelf, launch_failed, save_failed,
    startup_setup, startup_failed, about_title, about_credit, about_intro, about_help, github_failed,
    count
};

inline constexpr auto translations = std::to_array<std::array<const wchar_t*, 3>>({
    {L"Open shelf", L"Ouvrir le lanceur", L"فتح لوحة التطبيقات"},
    {L"Manage apps", L"Gérer les applications", L"إدارة التطبيقات"},
    {L"Appearance", L"Apparence", L"المظهر"},
    {L"Panel options", L"Options du lanceur", L"خيارات لوحة التطبيقات"},
    {L"Language", L"Langue", L"اللغة"},
    {L"Start with Windows…", L"Démarrer avec Windows…", L"التشغيل مع Windows…"},
    {L"About", L"À propos", L"حول التطبيق"},
    {L"Exit Quiet Shelf", L"Quitter Quiet Shelf", L"إنهاء Quiet Shelf"},
    {L"System", L"Système", L"النظام"},
    {L"Light", L"Clair", L"فاتح"},
    {L"Dark", L"Sombre", L"داكن"},
    {L"Quick hover", L"Survol rapide", L"تمرير سريع"},
    {L"Longer hover", L"Survol prolongé", L"تمرير مطوّل"},
    {L"Click only", L"Clic uniquement", L"النقر فقط"},
    {L"Pin selected", L"Épingler", L"تثبيت المحدد"},
    {L"Browse…", L"Parcourir…", L"استعراض…"},
    {L"Refresh", L"Actualiser", L"تحديث"},
    {L"Move up", L"Monter", L"تحريك لأعلى"},
    {L"Move down", L"Descendre", L"تحريك لأسفل"},
    {L"Remove", L"Retirer", L"إزالة"},
    {L"Close", L"Fermer", L"إغلاق"},
    {L"Search installed apps", L"Rechercher dans les applications", L"البحث في التطبيقات المثبّتة"},
    {L"Settings unavailable. Showing starter apps.", L"Paramètres indisponibles. Applications par défaut affichées.", L"الإعدادات غير متاحة. تُعرض التطبيقات الافتراضية."},
    {L"Installed apps · Loading…", L"Applications installées · Chargement…", L"التطبيقات المثبّتة · جارٍ التحميل…"},
    {L"Installed apps · Unavailable", L"Applications installées · Indisponibles", L"التطبيقات المثبّتة · غير متاحة"},
    {L"Installed apps · No matches", L"Applications installées · Aucun résultat", L"التطبيقات المثبّتة · لا توجد نتائج"},
    {L"Installed apps", L"Applications installées", L"التطبيقات المثبّتة"},
    {L"Pinned apps", L"Applications épinglées", L"التطبيقات المثبّتة في اللوحة"},
    {L"%d of 32 pinned", L"%d épinglées sur 32", L"%d من 32 في اللوحة"},
    {L"The app is already pinned or the shelf has reached 32 apps.", L"L’application est déjà épinglée ou le lanceur contient 32 applications.", L"التطبيق مثبت بالفعل أو بلغت اللوحة حدّ 32 تطبيقًا."},
    {L"Local programs and shortcuts", L"Programmes locaux et raccourcis", L"البرامج المحلية والاختصارات"},
    {L"Pin an app or shortcut", L"Épingler une application ou un raccourci", L"تثبيت تطبيق أو اختصار"},
    {L"Choose a local executable or a shortcut to a local executable.", L"Choisissez un exécutable local ou un raccourci vers celui-ci.", L"اختر ملفًا تنفيذيًا محليًا أو اختصارًا يشير إليه."},
    {L"Right-click the tray icon to pin apps.", L"Clic droit sur l’icône pour épingler des applications.", L"انقر بزر الفأرة الأيمن على أيقونة شريط المهام لتثبيت التطبيقات."},
    {L"Windows could not open this app. If it moved or was removed, pin it again.", L"Windows n’a pas pu ouvrir cette application. Épinglez-la de nouveau si elle a été déplacée ou désinstallée.", L"تعذّر على Windows فتح هذا التطبيق. ثبّته مجددًا إذا نُقل أو أُزيل."},
    {L"Quiet Shelf could not save your changes. Use a folder you can write to.", L"Impossible d’enregistrer les modifications. Utilisez un dossier accessible en écriture.", L"تعذّر حفظ التغييرات. استخدم مجلدًا يمكنك الكتابة فيه."},
    {L"To start with Windows, install Quiet Shelf with its MSI and select Start with Windows in Setup.", L"Pour démarrer avec Windows, installez Quiet Shelf avec le fichier MSI et cochez l’option correspondante.", L"للتشغيل مع Windows، ثبّت Quiet Shelf بملف MSI وحدّد خيار التشغيل مع Windows في معالج التثبيت."},
    {L"Windows could not open Quiet Shelf Setup. Reopen the MSI to change the startup option.", L"Impossible d’ouvrir l’assistant de Quiet Shelf. Rouvrez le MSI pour modifier l’option de démarrage.", L"تعذّر فتح معالج تثبيت Quiet Shelf. أعد فتح ملف MSI لتغيير خيار التشغيل."},
    {L"About Quiet Shelf", L"À propos de Quiet Shelf", L"حول Quiet Shelf"},
    {L"Release 0.1.1 · Built by Yamen Alshafai", L"Version 0.1.1 · Conçu par Yamen Alshafai", L"الإصدار 0.1.1 · تصميم يامن الشافعي"},
    {L"A Windows tray launcher from the designer of Quiet Switch and Quiet Processes.", L"Un lanceur pour la zone de notification de Windows, par le créateur de Quiet Switch et de Quiet Processes.", L"مشغّل تطبيقات من منطقة الإعلام في Windows، من مصمّم Quiet Switch وQuiet Processes."},
    {L"Hover over the tray icon to open your pinned apps. Send feedback through GitHub.", L"Survolez l’icône de la zone de notification pour ouvrir vos applications épinglées. Envoyez vos commentaires sur GitHub.", L"مرّر المؤشر فوق الأيقونة في منطقة الإعلام لفتح تطبيقاتك المثبّتة. أرسل ملاحظاتك عبر GitHub."},
    {L"Windows could not open GitHub. Visit github.com/y-alshafai.", L"Impossible d’ouvrir GitHub. Accédez à github.com/y-alshafai.", L"تعذّر فتح GitHub. تفضّل بزيارة github.com/y-alshafai."},
});

static_assert(translations.size() == static_cast<std::size_t>(Text::count));

inline constexpr const wchar_t* language_names[]{L"English", L"Français", L"العربية"};

inline const wchar_t* tr(Language language, Text text) {
    return translations[static_cast<std::size_t>(text)][static_cast<std::size_t>(language)];
}

} // namespace shelf
