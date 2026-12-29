package dev.termweb;

import android.app.*;
import android.content.*;
import android.net.Uri;
import android.os.*;
import android.webkit.*;
import android.widget.*;
import org.json.JSONObject;
import java.io.*;
import java.util.*;

public class MainActivity extends Activity {
    static final String HOME = "file:///android_asset/start.html";
    static final String[] COLORS = {"#9fe8a8", "#ffc864", "#e6edf3"};
    static final String[] ENGINES = {"https://html.duckduckgo.com/html/?q=", "https://search.brave.com/search?q=", "https://www.startpage.com/do/search?q="};

    final List<WebView> tabs = new ArrayList<>();
    int active = 0;
    WebView bar;
    FrameLayout pages;
    SharedPreferences prefs;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("termweb", MODE_PRIVATE);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        bar = new WebView(this);
        bar.getSettings().setJavaScriptEnabled(true);
        // Only the bar gets this bridge, so websites cannot send commands.
        bar.addJavascriptInterface(new Object() {
            @JavascriptInterface public void cmd(String line) { runOnUiThread(() -> command(line)); }
        }, "app");
        bar.setWebViewClient(new WebViewClient() {
            @Override public void onPageFinished(WebView v, String url) { refresh(); }
        });
        pages = new FrameLayout(this);
        root.addView(bar, new LinearLayout.LayoutParams(-1, (int) (90 * getResources().getDisplayMetrics().density)));
        root.addView(pages, new LinearLayout.LayoutParams(-1, 0, 1));
        setContentView(root);
        bar.loadUrl("file:///android_asset/bar.html");
        newTab(HOME);
    }

    void newTab(String url) {
        WebView w = new WebView(this);
        WebSettings s = w.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setBuiltInZoomControls(true);
        s.setDisplayZoomControls(false);
        w.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                String scheme = r.getUrl().getScheme();
                return !("http".equals(scheme) || "https".equals(scheme));
            }
            @Override public void onPageFinished(WebView v, String u) {
                if (u.startsWith("http")) {
                    String h = prefs.getString("history", "");
                    prefs.edit().putString("history", (u + "\n" + h).substring(0, Math.min(5000, u.length() + 1 + h.length()))).apply();
                }
                if (u.startsWith("https://html.duckduckgo.com/")) v.evaluateJavascript(asset("results.js") + "(" + JSONObject.quote(color()) + ")", null);
                refresh();
            }
        });
        w.setWebChromeClient(new WebChromeClient() {
            @Override public void onReceivedTitle(WebView v, String t) { refresh(); }
        });
        w.setDownloadListener((u, agent, disposition, mime, length) -> {
            if (!u.startsWith("http")) { toast("this download type is not supported"); return; }
            String name = URLUtil.guessFileName(u, disposition, mime);
            DownloadManager.Request r = new DownloadManager.Request(Uri.parse(u));
            String cookie = CookieManager.getInstance().getCookie(u);
            if (cookie != null) r.addRequestHeader("Cookie", cookie);
            r.addRequestHeader("User-Agent", agent);
            r.setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
            r.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name);
            ((DownloadManager) getSystemService(DOWNLOAD_SERVICE)).enqueue(r);
            toast("downloading " + name);
        });
        tabs.add(w);
        pages.addView(w);
        w.loadUrl(url);
        show(tabs.size() - 1);
    }

    String asset(String name) {
        try (InputStream in = getAssets().open(name)) {
            Scanner s = new Scanner(in, "UTF-8").useDelimiter("\\A");
            return s.hasNext() ? s.next() : "";
        } catch (IOException e) { return ""; }
    }
    String color() { return COLORS[prefs.getInt("color", 0)]; }
    void toast(String text) { Toast.makeText(this, text, Toast.LENGTH_SHORT).show(); }

    void show(int n) {
        active = n;
        for (int k = 0; k < tabs.size(); k++) tabs.get(k).setVisibility(k == n ? WebView.VISIBLE : WebView.GONE);
        refresh();
    }

    void refresh() {
        if (tabs.isEmpty()) return;
        StringBuilder names = new StringBuilder("[");
        for (WebView w : tabs) names.append(JSONObject.quote(w.getTitle() == null ? "new tab" : w.getTitle())).append(',');
        String u = tabs.get(active).getUrl();
        if (u == null || !u.startsWith("http")) u = "";
        bar.evaluateJavascript("render(" + names + "]," + active + "," + JSONObject.quote(u) + "," + JSONObject.quote(color()) + ")", null);
    }

    void open(String input) {
        String url = input.startsWith("http://") || input.startsWith("https://") ? input
            : !input.contains(" ") && input.contains(".") ? "https://" + input
            : ENGINES[prefs.getInt("engine", 0)] + Uri.encode(input);
        tabs.get(active).loadUrl(url);
    }

    void command(String line) {
        String[] p = line.split(" ", 2);
        String arg = p.length > 1 ? p[1] : "";
        WebView tab = tabs.get(active);
        switch (p[0]) {
            case "open": open(arg); break;
            case "back": if (tab.canGoBack()) tab.goBack(); break;
            case "forward": if (tab.canGoForward()) tab.goForward(); break;
            case "reload": tab.reload(); break;
            case "home": tab.loadUrl(HOME); break;
            case "newtab": newTab(HOME); break;
            case "tab": show(Integer.parseInt(arg)); break;
            case "close":
                if (tabs.size() == 1) { toast("last tab"); break; }
                int i = Integer.parseInt(arg);
                WebView old = tabs.remove(i);
                pages.removeView(old);
                old.destroy();
                show(i < active ? active - 1 : Math.min(active, tabs.size() - 1));
                break;
            case "bm":
                String u = tab.getUrl();
                if (u != null && u.startsWith("http")) {
                    prefs.edit().putString("bms", prefs.getString("bms", "") + u + "\n").apply();
                    toast("bookmark saved");
                }
                break;
            case "bms": {
                String[] list = prefs.getString("bms", "").split("\n");
                new AlertDialog.Builder(this).setTitle(".:[ bookmarks ]:.")
                    .setItems(list, (d, k) -> { if (!list[k].isEmpty()) open(list[k]); }).show();
                break;
            }
            case "settings": {
                String[] items = {"color: green", "color: amber", "color: white", "search: duckduckgo", "search: brave", "search: startpage", "clear history"};
                new AlertDialog.Builder(this).setTitle(".:[ settings ]:.").setItems(items, (d, k) -> {
                    if (k < 3) prefs.edit().putInt("color", k).apply();
                    else if (k < 6) prefs.edit().putInt("engine", k - 3).apply();
                    else { prefs.edit().remove("history").apply(); tab.clearHistory(); }
                    refresh();
                }).show();
                break;
            }
        }
    }

    @Override public void onBackPressed() {
        if (tabs.get(active).canGoBack()) tabs.get(active).goBack();
        else super.onBackPressed();
    }
}
