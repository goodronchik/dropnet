import React, { useEffect, useState, useRef, ErrorInfo, ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { openPath, revealItemInDir } from '@tauri-apps/plugin-opener';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { 
  Send, Download, Monitor, History, Settings, 
  Wifi, FolderUp, File, FileArchive, FileText, 
  Smartphone, Laptop, HardDrive, Tv, Pause, X, CheckCircle2
} from 'lucide-react';

interface Device {
  id: string;
  name: string;
  ip: string;
  os: string;
  lastSeen: number;
  isOnline?: boolean;
}

// Защита от падения при ошибках JSON/React
class ErrorBoundary extends React.Component<{children: ReactNode}, {hasError: boolean}> {
  constructor(props: {children: ReactNode}) {
    super(props);
    this.state = { hasError: false };
  }
  static getDerivedStateFromError(_: Error) { return { hasError: true }; }
  componentDidCatch(error: Error, errorInfo: ErrorInfo) {
    console.error("UI Error:", error, errorInfo);
  }
  render() {
    if (this.state.hasError) {
      return <div className="text-white p-10 bg-slate-900 h-screen flex items-center justify-center">Ошибка интерфейса. Проверьте консоль.</div>;
    }
    return this.props.children;
  }
}

const getDeviceIcon = (type: string) => {
  switch(type) {
    case 'phone': return <Smartphone size={20} />;
    case 'laptop': return <Laptop size={20} />;
    case 'server': return <HardDrive size={20} />;
    case 'tv': return <Tv size={20} />;
    default: return <Monitor size={20} />;
  }
};

export default function App() {
  const [activeTab, setActiveTab] = useState('send');
  const [isVisible, setIsVisible] = useState(true);
  const [discoveredDevices, setDiscoveredDevices] = useState<Device[]>([]);
  const [myDevice, setMyDevice] = useState<{name: string, os: string, ip: string, ssid: string} | null>(null);
  const [selectedFiles, setSelectedFiles] = useState<{name: string, size: number, path: string}[]>([]);
  const [isDragging, setIsDragging] = useState(false);
  const dropZoneRef = useRef<HTMLDivElement>(null);
  const [activeTransfers, setActiveTransfers] = useState<Record<string, any>>({});
  const [recentFiles, setRecentFiles] = useState<any[]>([]);
  const [knownDevices, setKnownDevices] = useState<any[]>(() => {
    const saved = localStorage.getItem('knownDevices_v2');
    return saved ? JSON.parse(saved) : [];
  });
  const [receivedFiles, setReceivedFiles] = useState<any[]>(() => {
    const saved = localStorage.getItem('receivedFiles');
    return saved ? JSON.parse(saved) : [];
  });
  const [transferHistory, setTransferHistory] = useState<any[]>(() => {
    const saved = localStorage.getItem('transferHistory');
    return saved ? JSON.parse(saved) : [];
  });

  // Слушатели прогресса и завершения передач
  useEffect(() => {
    const unlistenProgress = listen<any>('transfer-progress', (event) => {
      setActiveTransfers((prev) => ({ ...prev, [event.payload.filename]: event.payload }));
    });
    const unlistenComplete = listen<any>('transfer-complete', (event) => {
      // Когда передача завершена (мы добавим это событие на след. шаге, пока просто очищаем прогресс)
      setActiveTransfers((prev) => {
        const newState = { ...prev };
        delete newState[event.payload];
        return newState;
      });
    });

    const unlistenFinished = listen<any>('transfer-finished', (event) => {
      const data = event.payload;
      const record = {
        ...data,
        timestamp: Date.now(),
        id: Date.now().toString() + Math.random().toString(36).substr(2, 5)
      };

      // Добавляем в общую историю (храним последние 100 записей)
      setTransferHistory(prev => {
        const updated = [record, ...prev].slice(0, 100);
        localStorage.setItem('transferHistory', JSON.stringify(updated));
        return updated;
      });

      // Если файл входящий и успешный — добавляем в Инбокс (Получить)
      if (data.direction === 'in' && data.success) {
        setReceivedFiles(prev => {
          const updated = [record, ...prev];
          localStorage.setItem('receivedFiles', JSON.stringify(updated));
          return updated;
        });
      }
    });

    return () => {
      unlistenProgress.then(f => f());
      unlistenComplete.then(f => f());
      unlistenFinished.then(f => f());
    };
  }, []);

  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent(async (event) => {
      const dropZone = dropZoneRef.current;
      if (!dropZone) return;

      const rect = dropZone.getBoundingClientRect();
      const scaleFactor = await getCurrentWindow().scaleFactor();

      const isInside = (pos: { x: number, y: number }) => {
        // Переводим физические пиксели в логические (CSS пиксели)
        const x = pos.x / scaleFactor;
        const y = pos.y / scaleFactor;
        return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
      };

      if (event.payload.type === 'over') {
        setIsDragging(isInside(event.payload.position));
      } else if (event.payload.type === 'drop') {
        if (isInside(event.payload.position)) {
          setIsDragging(false);
          const paths = event.payload.paths;
          if (paths && paths.length > 0) {
            invoke<any[]>('get_files_info', { paths }).then(setSelectedFiles);
          }
        } else {
          setIsDragging(false);
        }
      } else if (event.payload.type === 'leave') {
        setIsDragging(false);
      }
    });
    return () => { unlisten.then(f => f()); };
  }, []);

  useEffect(() => {
    invoke<{name: string, os: string, ip: string, ssid: string}>('get_my_device_info')
      .then(setMyDevice)
      .catch(console.error);

    const unlisten = listen<any>('device-discovered', (event) => {
      const newDevice = event.payload;
      setDiscoveredDevices((prev) => {
        const existing = prev.find(d => d.ip === newDevice.ip);
        if (existing) {
          return prev.map(d => d.ip === newDevice.ip ? { ...d, lastSeen: Date.now(), isOnline: true } : d);
        }
        return [...prev, { ...newDevice, lastSeen: Date.now(), isOnline: true }];
      });

      setKnownDevices(prev => {
        const updated = prev.filter(d => d.ip !== newDevice.ip);
        const newList = [...updated, { ...newDevice, lastSeen: Date.now() }];
        localStorage.setItem('knownDevices_v2', JSON.stringify(newList));
        return newList;
      });
    });
    return () => { unlisten.then(f => f()); };
  }, []);

  // Таймер: 10 сек до оффлайна, 60 сек до полного удаления из knownDevices
  useEffect(() => {
    const interval = setInterval(() => {
      setKnownDevices((prev) => {
        const updated = prev.map(d => {
          const online = discoveredDevices.find(onlineDev => onlineDev.ip === d.ip);
          const lastSeen = online ? online.lastSeen : d.lastSeen;
          return {
            ...d,
            lastSeen,
            isOnline: (Date.now() - lastSeen) < 10000 // 10 секунд до оффлайна
          };
        }).filter(d => (Date.now() - d.lastSeen) < 60000); // 60 секунд до полного удаления

        localStorage.setItem('knownDevices_v2', JSON.stringify(updated));
        return updated;
      });
    }, 1000);
    return () => clearInterval(interval);
  }, [discoveredDevices]);

  const handleSelectFiles = async () => {
    try {
      const paths = await open({ multiple: true, directory: false });
      if (paths && Array.isArray(paths)) {
        const fileInfos = await invoke<any[]>('get_files_info', { paths });
        setSelectedFiles(fileInfos);
      }
    } catch (e) {
      console.error(e);
    }
  };

  const formatSize = (bytes: number) => {
    if (bytes === 0) return '0 Б';
    const k = 1024;
    const sizes = ['Б', 'КБ', 'МБ', 'ГБ'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
  };

  const handleSendToDevice = async (deviceIp: string) => {
    try {
      if (selectedFiles.length > 0) {
        // Если файлы уже выбраны в интерфейсе — отправляем их все
        for (const file of selectedFiles) {
          await invoke('send_file', { ip: deviceIp, path: file.path });
        }
        alert(`Успешно отправлено ${selectedFiles.length} файл(ов)!`);
        setSelectedFiles([]); // Очищаем список после отправки
      } else {
        // Если файлы не выбраны — открываем диалог и сразу шлем
        const paths = await open({ multiple: true, directory: false });
        if (paths && Array.isArray(paths)) {
          for (const path of paths) {
            await invoke('send_file', { ip: deviceIp, path });
          }
          alert('Файл(ы) успешно отправлен(ы)!');
        }
      }
    } catch (e) {
      alert('Ошибка отправки: ' + e);
    }
  };

  const totalSize = selectedFiles.reduce((acc, f) => acc + f.size, 0);

  const allDevices = knownDevices.map(known => {
    const online = discoveredDevices.find(d => d.ip === known.ip);
    return {
      ...known,
      isOnline: !!online && online.isOnline,
      lastSeen: online ? online.lastSeen : known.lastSeen
    };
  });

  const handleOpenFile = async (path: string) => {
    try {
      await openPath(path);
    } catch (e) {
      console.error("Ошибка открытия файла:", e);
    }
  };

  const handleShowInFolder = async (path: string) => {
    try {
      await revealItemInDir(path);
    } catch (e) {
      console.error("Ошибка открытия папки:", e);
    }
  };

  return (
    <ErrorBoundary>
      <div className="flex flex-col h-screen bg-slate-900 text-slate-200 font-sans selection:bg-blue-500/30">
        {/* HEADER */}
        <header className="flex items-center h-14 bg-slate-950 border-b border-slate-800 w-full overflow-hidden">
          {/* Левая часть (строго под ширину сайдбара 285px) */}
          <div className="w-[285px] shrink-0 h-full flex items-center justify-center border-r border-b border-slate-800">
            <div className="flex items-center gap-2 text-blue-400 font-semibold whitespace-nowrap transition-transform duration-200 hover:scale-110 cursor-default">
              <Wifi size={18} />
              <span>DropNet • Локальный обмен</span>
            </div>
          </div>

          {/* Центральная часть (Сеть + Статус) */}
          <div className="flex-1 flex items-center px-4 gap-4 min-w-0">
            <div className="text-sm text-slate-400 truncate flex items-center gap-1 min-w-0">
              <span>Локальная сеть:</span>
              <span className="text-slate-200">{myDevice?.ssid ? `Wi-Fi Сеть - ${myDevice.ssid}` : 'Wi-Fi Сеть'}</span>
              <span className="text-slate-500">({myDevice?.ip || '...'})</span>
            </div>

            {/* Бейдж статуса */}
            {(!myDevice || myDevice.ip === '127.0.0.1') ? (
              <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-red-500/10 text-red-400 text-xs shrink-0 whitespace-nowrap">
                <span className="w-1.5 h-1.5 rounded-full bg-red-400"></span> Не в сети
              </span>
            ) : isVisible ? (
              <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-green-500/10 text-green-400 text-xs shrink-0 whitespace-nowrap">
                <span className="w-1.5 h-1.5 rounded-full bg-green-400"></span> В сети • Виден всем
              </span>
            ) : (
              <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-slate-500/10 text-slate-400 text-xs shrink-0 whitespace-nowrap">
                <span className="w-1.5 h-1.5 rounded-full bg-slate-400"></span> В сети • Скрыт
              </span>
            )}
          </div>

          {/* Правая часть (Моё устройство) */}
          <div className="pr-6 flex items-center gap-2 text-sm text-slate-400 shrink-0 whitespace-nowrap">
            Моё устройство: <Monitor size={16} />
            <span className="text-slate-200">
              {myDevice ? `${myDevice.name} (${myDevice.os}) • ${myDevice.ip}` : 'Загрузка...'}
            </span>
          </div>
        </header>

        <div className="flex flex-1 overflow-hidden">
          {/* SIDEBAR */}
          <aside className="w-[285px] shrink-0 bg-slate-950 border-r border-slate-800 flex flex-col justify-between">
            <nav className="p-4 space-y-1">
              <button onClick={() => setActiveTab('send')} className={`w-full flex items-center gap-3 px-4 py-2.5 rounded-lg text-sm font-medium transition ${activeTab === 'send' ? 'bg-blue-600/10 text-blue-400' : 'hover:bg-slate-800 text-slate-300'}`}>
                <Send size={18} /> Отправить
              </button>
              <button onClick={() => setActiveTab('receive')} className={`w-full flex items-center justify-between px-4 py-2.5 rounded-lg text-sm font-medium transition ${activeTab === 'receive' ? 'bg-blue-600/10 text-blue-400' : 'hover:bg-slate-800 text-slate-300'}`}>
                <div className="flex items-center gap-3"><Download size={18} /> Получить</div>
                <span className="bg-slate-800 text-slate-300 px-2 py-0.5 rounded-full text-xs">{receivedFiles.length > 0 ? receivedFiles.length : ''}</span>
              </button>
              <button onClick={() => setActiveTab('devices')} className={`w-full flex items-center justify-between px-4 py-2.5 rounded-lg text-sm font-medium transition ${activeTab === 'devices' ? 'bg-blue-600/10 text-blue-400' : 'hover:bg-slate-800 text-slate-300'}`}>
                <div className="flex items-center gap-3"><Monitor size={18} /> Устройства</div>
                <span className="bg-slate-800 text-slate-300 px-2 py-0.5 rounded-full text-xs">{knownDevices.length}</span>
              </button>
              <button onClick={() => setActiveTab('history')} className={`w-full flex items-center gap-3 px-4 py-2.5 rounded-lg text-sm font-medium transition ${activeTab === 'history' ? 'bg-blue-600/10 text-blue-400' : 'hover:bg-slate-800 text-slate-300'}`}>
                <History size={18} /> История
              </button>
              <button className="w-full flex items-center gap-3 px-4 py-2.5 rounded-lg text-sm font-medium hover:bg-slate-800 text-slate-300 transition">
                <Settings size={18} /> Настройки
              </button>
            </nav>
            
            <div className="p-4 border-t border-slate-800 text-sm">
              <div className="flex items-center justify-between mb-4">
                <div>
                  <div className="text-slate-400 text-xs">Режим видимости:</div>
                  <div className="text-slate-200 font-medium">{isVisible ? 'Виден всем' : 'Скрыт'}</div>
                </div>
                <button onClick={() => {
                  const newState = !isVisible;
                  setIsVisible(newState);
                  invoke('set_visibility', { isVisible: newState }).catch(console.error);
                }} className={`w-10 h-5 rounded-full relative transition-colors duration-300 ${isVisible ? 'bg-blue-600' : 'bg-slate-700'}`}>
                  <div className={`absolute top-0.5 left-0.5 w-4 h-4 bg-white rounded-full transition-transform duration-300 ${isVisible ? 'translate-x-5' : 'translate-x-0'}`} />
                </button>
              </div>
              <div className="text-slate-400 text-xs">Папка хранения:</div>
              <div className="text-slate-200 font-mono text-xs">Downloads/DropNet</div>
            </div>
          </aside>

          {/* MAIN CONTENT */}
          <main className="flex-1 min-w-0 flex overflow-hidden">
            {activeTab === 'send' ? (
              <div className="flex-1 min-w-0 overflow-y-auto p-6 flex flex-col gap-6">
                <div ref={dropZoneRef} className={`border-2 border-dashed rounded-xl p-8 flex flex-col items-center justify-center ${isDragging ? 'border-blue-500 bg-blue-500/10' : 'border-slate-700 bg-slate-800/20 hover:bg-slate-800/40'} transition cursor-pointer group`}>
                  <div className="w-16 h-16 mb-4 bg-blue-500/10 rounded-full flex items-center justify-center group-hover:scale-110 transition">
                    <FolderUp size={32} className="text-blue-400" />
                  </div>
                  <h2 className="text-lg font-medium text-slate-200 mb-4">Перетащите файлы и папки сюда или выберите</h2>
                  <div className="flex gap-3">
                    <button onClick={handleSelectFiles} className="px-4 py-2 bg-blue-600 hover:bg-blue-700 text-white rounded-lg text-sm font-medium flex items-center gap-2 transition">
                      <File size={16} /> Выбрать файлы
                    </button>
                    <button className="px-4 py-2 bg-slate-700 hover:bg-slate-600 text-white rounded-lg text-sm font-medium flex items-center gap-2 transition">
                      <FolderUp size={16} /> Выбрать папку
                    </button>
                  </div>
                </div>

                <div>
                  <div className="flex justify-between text-sm text-slate-400 mb-2">
                    <span>Выбрано: {selectedFiles.length} файл(ов) ({formatSize(totalSize)})</span>
                  </div>
                  <div className="space-y-2">
                    {selectedFiles.map((file, idx) => (
                      <div key={idx} className="flex items-center justify-between p-3 bg-slate-800/50 rounded-lg border border-slate-700/50">
                        <div className="flex items-center gap-3">
                          <File size={20} className="text-blue-400" />
                          <span className="text-sm font-medium text-slate-200">{file.name}</span>
                        </div>
                        <span className="text-sm text-slate-400">{formatSize(file.size)}</span>
                      </div>
                    ))}
                  </div>
                </div>

                <div>
                  <h3 className="text-sm font-medium text-slate-300 mb-3">Устройства в локальной сети (Обнаружено: {discoveredDevices.length})</h3>
                  {discoveredDevices.length === 0 ? (
                    <div className="p-4 bg-slate-800/40 rounded-xl border border-slate-700/50 text-sm text-slate-400">
                      Поиск устройств в сети... Убедитесь, что другие устройства запущены.
                    </div>
                  ) : (
                  <div className="grid grid-cols-2 gap-3">
                    {allDevices.map(device => (
                      <div key={device.id} className={`p-4 bg-slate-800/40 rounded-xl border border-slate-700/50 hover:border-slate-600 transition ${!device.isOnline ? 'opacity-50' : ''}`}>
                        <div className="flex justify-between items-start mb-4">
                          <div className="flex items-center gap-3">
                            <div className="p-2 bg-slate-700 rounded-lg text-slate-300">
                              {getDeviceIcon(device.os)}
                            </div>
                            <div>
                              <div className="text-sm font-medium text-slate-200">{device.name}</div>
                              <div className="text-xs text-slate-400">{device.os} • {device.ip}</div>
                            </div>
                          </div>
                          <div className={`w-2 h-2 rounded-full ${device.isOnline ? 'bg-green-500' : 'bg-slate-500'}`} />
                        </div>
                        <button onClick={() => handleSendToDevice(device.ip)} className="w-full py-1.5 bg-slate-700 hover:bg-blue-600 text-white rounded-lg text-sm font-medium flex items-center justify-center gap-2 transition">
                          <Send size={14} /> Отправить
                        </button>
                      </div>
                    ))}
                  </div>
                  )}
                </div>
              </div>
            ) : activeTab === 'devices' ? (
              <div className="flex-1 min-w-0 overflow-y-auto p-6">
                <h2 className="text-xl font-bold mb-4 text-slate-200">Все устройства в сети</h2>
                <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
                  {knownDevices.sort((a, b) => b.lastSeen - a.lastSeen).map(device => (
                    <div key={device.ip} className={`p-4 bg-slate-800/40 rounded-xl border border-slate-700/50 transition ${!device.isOnline ? 'opacity-50' : ''}`}>
                      <div className="flex justify-between items-start mb-4">
                        <div className="flex items-center gap-3">
                          <div className="p-2 bg-slate-700 rounded-lg text-slate-300">
                            {getDeviceIcon(device.os)}
                          </div>
                          <div>
                            <div className="text-sm font-medium text-slate-200">{device.name}</div>
                            <div className="text-xs text-slate-400">{device.os} • {device.ip}</div>
                          </div>
                        </div>
                        <div className={`w-2 h-2 rounded-full ${device.isOnline ? 'bg-green-500' : 'bg-slate-500'}`} />
                      </div>
                      <button onClick={() => handleSendToDevice(device.ip)} className="w-full py-1.5 bg-slate-700 hover:bg-blue-600 text-white rounded-lg text-sm font-medium flex items-center justify-center gap-2 transition">
                        <Send size={14} /> Отправить
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            ) : activeTab === 'receive' ? (
              <div className="p-6 h-full overflow-y-auto">
                <div className="flex justify-between items-center mb-6">
                  <h2 className="text-xl font-bold text-slate-200">Полученные файлы</h2>
                  {receivedFiles.length > 0 && (
                    <button 
                      onClick={() => { setReceivedFiles([]); localStorage.removeItem('receivedFiles'); }} 
                      className="text-sm text-red-400 hover:text-red-300 transition"
                    >
                      Очистить список
                    </button>
                  )}
                </div>

                {receivedFiles.length === 0 ? (
                  <div className="text-center text-slate-500 py-10 bg-slate-800/20 rounded-xl border border-slate-700/50">
                    Вы пока не получили ни одного файла.
                  </div>
                ) : (
                  <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
                    {receivedFiles.map((file) => (
                      <div key={file.id} className="p-4 bg-slate-800/40 rounded-xl border border-slate-700/50 flex flex-col justify-between">
                        <div>
                          <div className="flex items-center gap-2 mb-2">
                            <FileText size={20} className="text-blue-400 shrink-0" />
                            <span className="text-sm font-medium text-slate-200 truncate">{file.filename}</span>
                          </div>
                          <div className="text-xs text-slate-400 mb-4">
                            {new Date(file.timestamp).toLocaleString()}
                          </div>
                        </div>
                        <div className="flex gap-2 mt-auto">
                          <button onClick={() => handleOpenFile(file.path)} className="flex-1 py-1.5 bg-blue-600 hover:bg-blue-700 text-white rounded-lg text-xs font-medium transition">
                            Открыть
                          </button>
                          <button onClick={() => handleShowInFolder(file.path)} className="flex-1 py-1.5 bg-slate-700 hover:bg-slate-600 text-white rounded-lg text-xs font-medium transition">
                            Папка
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            ) : activeTab === 'history' ? (
              <div className="p-6 h-full overflow-y-auto">
                <div className="flex justify-between items-center mb-6">
                  <h2 className="text-xl font-bold text-slate-200">История передач</h2>
                  {transferHistory.length > 0 && (
                    <button 
                      onClick={() => { setTransferHistory([]); localStorage.removeItem('transferHistory'); }} 
                      className="text-sm text-red-400 hover:text-red-300 transition"
                    >
                      Очистить историю
                    </button>
                  )}
                </div>

                {transferHistory.length === 0 ? (
                  <div className="text-center text-slate-500 py-10 bg-slate-800/20 rounded-xl border border-slate-700/50">
                    История пока пуста.
                  </div>
                ) : (
                  <div className="flex flex-col gap-2">
                    {transferHistory.map((item) => (
                      <div key={item.id} className="flex items-center justify-between p-3 bg-slate-800/30 rounded-lg border border-slate-700/50">
                        <div className="flex items-center gap-3 min-w-0">
                          <div className={`p-2 rounded-lg ${item.direction === 'in' ? 'bg-green-500/10 text-green-400' : 'bg-blue-500/10 text-blue-400'}`}>
                            {item.direction === 'in' ? <Download size={18} /> : <Send size={18} />}
                          </div>
                          <div className="min-w-0">
                            <div className="text-sm font-medium text-slate-200 truncate">{item.filename}</div>
                            <div className="text-xs text-slate-400">
                              {item.direction === 'in' ? 'Получен' : 'Отправлен'} • {new Date(item.timestamp).toLocaleString()}
                            </div>
                          </div>
                        </div>
                        <div className="shrink-0 ml-4">
                          {item.success ? (
                            <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-green-500/10 text-green-400 text-xs">
                              <CheckCircle2 size={12} /> Успешно
                            </span>
                          ) : (
                            <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-red-500/10 text-red-400 text-xs">
                              <X size={12} /> Ошибка
                            </span>
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            ) : null}

            {/* RIGHT PANEL */}
            <div className="w-80 shrink-0 bg-slate-900 border-l border-slate-800 p-5 flex flex-col gap-6 overflow-y-auto">
              <div>
                <h3 className="text-sm font-medium text-slate-300 mb-3">Активные передачи</h3>
                <div className="space-y-2">
                  {Object.values(activeTransfers).map((t: any) => (
                    <div key={t.filename} className="p-4 bg-slate-800/60 rounded-xl border border-slate-700/50">
                      <div className="flex justify-between text-sm mb-1">
                        <span className="font-medium text-slate-200 truncate pr-2">{t.direction === 'out' ? 'Отправка: ' : 'Получение: '} {t.filename}</span>
                      </div>
                      <div className="w-full h-1.5 bg-slate-700 rounded-full mb-2 overflow-hidden">
                        <div className="h-full bg-blue-500 transition-all duration-300" style={{ width: `${t.percent}%` }} />
                      </div>
                      <div className="flex justify-between items-center text-xs text-slate-400">
                        <span>{t.percent}% ({(t.bytes_transferred / 1024 / 1024).toFixed(1)} / {(t.total_bytes / 1024 / 1024).toFixed(1)} МБ)</span>
                        <div className="flex gap-1">
                          <button onClick={() => invoke('toggle_pause_transfer', { filename: t.filename })} className="p-1 hover:bg-slate-700 rounded text-slate-300 transition">
                            <Pause size={14} />
                          </button>
                          <button onClick={() => invoke('cancel_transfer', { filename: t.filename })} className="p-1 hover:bg-slate-700 rounded text-red-400 transition">
                            <X size={14} />
                          </button>
                        </div>
                      </div>
                    </div>
                  ))}
                  {Object.keys(activeTransfers).length === 0 && (
                    <div className="text-sm text-slate-500 text-center py-4">Нет активных передач</div>
                  )}
                </div>
              </div>

              <div>
                <h3 className="text-sm font-medium text-slate-300 mb-3">Недавние файлы</h3>
                <div className="space-y-2">
                  {/* Пока оставляем моковые данные, но структура готова для реальных */}
                  <div className="p-3 bg-slate-800/40 rounded-lg border border-slate-700/50">
                    <div className="flex items-center gap-2 mb-1">
                      <File size={16} className="text-green-400" />
                      <span className="text-sm font-medium text-slate-200">Успешно передано</span>
                    </div>
                    <div className="text-xs text-slate-500">История появится здесь</div>
                  </div>
                </div>
              </div>
            </div>
          </main>
        </div>
      </div>
    </ErrorBoundary>
  );
}