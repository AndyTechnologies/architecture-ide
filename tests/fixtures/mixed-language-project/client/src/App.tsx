import { useState, useEffect } from 'react';

interface RustData {
  message: string;
  data: number[];
}

function App() {
  const [rustData, setRustData] = useState<RustData | null>(null);
  const [loading, setLoading] = useState(false);

  const fetchRustData = async () => {
    setLoading(true);
    try {
      // In real app, this would call a Tauri command or HTTP endpoint
      const response = await fetch('/api/rust-data');
      const data = await response.json();
      setRustData(data);
    } catch (error) {
      console.error('Failed to fetch Rust data:', error);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    fetchRustData();
  }, []);

  return (
    <div className="app">
      <h1>Mixed Language Project</h1>
      <button onClick={fetchRustData} disabled={loading}>
        {loading ? 'Loading...' : 'Fetch Rust Data'}
      </button>
      {rustData && (
        <pre>{JSON.stringify(rustData, null, 2)}</pre>
      )}
    </div>
  );
}

export default App;